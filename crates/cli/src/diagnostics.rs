//! All source coordinates refer to original bytes. Expand tabs and replace
//! control characters only in the human-readable excerpt.
use crate::{explain, ja};
use kakoi_core::{Diagnostic, DiagnosticCode, Span};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
};
use unicode_width::UnicodeWidthStr;

pub(crate) const REPORTED_ERROR: &str = "\0kakoi diagnostic already reported";

pub fn status(code: &str) -> u8 {
    match code {
        "UnsupportedCore" | "UnsupportedExtension" => 3,
        "ResourceLimit" => 4,
        "InternalError" => 5,
        _ => 1,
    }
}

fn span(Span(start, end): Span) -> Value {
    json!({"start":start,"end":end})
}

fn project_json_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn json_record(file: &Path, d: &Diagnostic) -> Value {
    json_record_with_context(file, d, None)
}

fn json_record_with_context(file: &Path, d: &Diagnostic, context: Option<(&str, &str)>) -> Value {
    json_record_with_project_context(file, d, context, &[])
}

#[derive(Clone, Debug)]
pub(crate) struct ProjectRelated {
    pub file: std::path::PathBuf,
    pub package: String,
    pub module: String,
    pub span: Span,
    pub message: String,
}

fn json_record_with_project_context(
    file: &Path,
    d: &Diagnostic,
    context: Option<(&str, &str)>,
    cross_file: &[ProjectRelated],
) -> Value {
    let file = context.map_or_else(
        || file.to_string_lossy().into_owned(),
        |_| project_json_path(file),
    );
    let mut record = json!({
        "version":1, "severity":"error", "code":d.code, "message":d.message,
        "file":file, "span":span(d.span),
        "phase": (d.phase!=0).then_some(d.phase),
        "evidence":d.evidence.as_ref().map(|e|json!({
            "destination":e.destination,"expected":e.expected,"actual":e.actual
        })),
        "related":d.related.iter().map(|r|json!({
            "span":span(r.span),"message":r.message
        })).collect::<Vec<_>>()
    });
    if let Some((package, module)) = context {
        record["package"] = json!(package);
        record["module"] = if module.is_empty() {
            Value::Null
        } else {
            json!(module)
        };
        record["cross_file_related"] = json!(cross_file.iter().map(|related| json!({
            "file": project_json_path(&related.file),
            "package": related.package,
            "module": if related.module.is_empty() { Value::Null } else { json!(related.module) },
            "span": span(related.span),
            "message": related.message,
        })).collect::<Vec<_>>());
    }
    record
}

pub fn report_project(
    file: &Path,
    input: &[u8],
    errors: &[Diagnostic],
    json: bool,
    package: &str,
    module: &str,
    cross_file: &[ProjectRelated],
) -> io::Result<()> {
    if !json {
        report(file, input, errors, false, Language::English)?;
        if !cross_file.is_empty() {
            let mut out = io::stderr().lock();
            for related in cross_file {
                writeln!(
                    out,
                    "  = {}:{}..{}: {}",
                    clean(&related.file.to_string_lossy()),
                    related.span.0,
                    related.span.1,
                    related.message
                )?;
            }
            out.flush()?;
        }
        return Ok(());
    }
    let mut out = io::stderr().lock();
    for diagnostic in errors {
        writeln!(
            out,
            "{}",
            json_record_with_project_context(file, diagnostic, Some((package, module)), cross_file,)
        )?;
    }
    out.flush()
}

pub fn driver(json: bool, file: Option<&Path>, status: u8, message: &str) {
    let mut err = io::stderr().lock();
    if json {
        let project_manifest = file.is_some_and(|path| {
            path.file_name()
                .is_some_and(|name| name == std::ffi::OsStr::new("Kakoi.toml"))
        });
        let mut record = json!({
            "version":1, "severity":"error",
            "code": if status==2 {"UsageError"} else {"DriverError"},
            "message":message,
            "file": if project_manifest { Some(std::borrow::Cow::Borrowed("Kakoi.toml")) } else { file.map(Path::to_string_lossy) },
            "span":null, "phase":null, "related":[], "evidence":null
        });
        if project_manifest {
            record["package"] = Value::Null;
            record["module"] = Value::Null;
            record["cross_file_related"] = json!([]);
        }
        let _ = writeln!(err, "{record}");
    } else if status == 2 {
        // Only the static usage text contains intentional line breaks.
        let _ = writeln!(err, "{message}");
    } else {
        let _ = writeln!(err, "{}", clean(message));
    }
}

pub(crate) fn project_driver(
    json: bool,
    file: &Path,
    source_span: Option<std::ops::Range<usize>>,
    message: &str,
    context: Option<(&str, &str)>,
    source_code: Option<&str>,
    source_phase: Option<u8>,
) {
    if json {
        let source_error = context.is_some();
        let (package, module) = context.unzip();
        let module = module.filter(|module| !module.is_empty());
        let record = json!({
            "version": 1,
            "severity": "error",
            "code": source_code.unwrap_or(if source_error { "InvalidDeclaration" } else { "DriverError" }),
            "message": message,
            "file": project_json_path(file),
            "span": source_span.map(|span| json!({"start":span.start,"end":span.end})),
            "phase": source_phase.or_else(|| source_error.then_some(4)),
            "related": [],
            "cross_file_related": [],
            "evidence": null,
            "package": package,
            "module": module,
        });
        let _ = writeln!(io::stderr().lock(), "{record}");
    } else {
        let location = source_span.map_or(String::new(), |span| {
            format!("[bytes {}..{}]: ", span.start, span.end)
        });
        let code = source_code.unwrap_or(if context.is_some() {
            "InvalidDeclaration"
        } else {
            "DriverError"
        });
        let _ = writeln!(
            io::stderr().lock(),
            "{}: {code} {location}{}",
            clean(&file.to_string_lossy()),
            clean(message)
        );
    }
}

#[derive(PartialEq, Eq)]
pub enum Language {
    English,
    Japanese,
}

pub fn report(
    file: &Path,
    input: &[u8],
    errors: &[Diagnostic],
    json: bool,
    language: Language,
) -> io::Result<()> {
    let mut out = io::stderr().lock();
    if json {
        for d in errors {
            writeln!(out, "{}", json_record(file, d))?;
        }
    } else {
        let lines = Lines::new(input);
        let path = clean(&file.to_string_lossy());
        for d in errors {
            let Span(start, end) = d.span;
            let (line, col) = lines.position(start);
            let japanese = language == Language::Japanese;
            let code = DiagnosticCode::from_name(d.code).unwrap_or(DiagnosticCode::InternalError);
            if japanese {
                let cause = ja::cause(d, code, input);
                writeln!(
                    out,
                    "{path}:{line}:{col}: エラー {} [バイト {start}..{end}]: {}",
                    d.code,
                    clean(&cause)
                )?;
            } else {
                writeln!(
                    out,
                    "{path}:{line}:{col}: {} [bytes {start}..{end}]: {}",
                    d.code, d.message
                )?;
            }
            lines.excerpt(&mut out, line, d.span)?;
            for (index, note) in d.related.iter().enumerate() {
                let (line, col) = lines.position(note.span.0);
                if japanese {
                    writeln!(
                        out,
                        "  = {line}:{col}: {}",
                        clean(&ja::note(d, code, index))
                    )?;
                } else {
                    writeln!(out, "  = {line}:{col}: {}", note.message)?;
                }
            }
            if japanese {
                writeln!(out, "  = ヒント: {}", explain::source(code).hint)?;
            }
        }
    }
    out.flush()
}

fn display_char(c: char) -> char {
    // Keep a pasted excerpt on one logical line in source order.
    if c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' |
        '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    {
        '�'
    } else {
        c
    }
}

pub(super) fn clean(text: &str) -> String {
    text.chars().map(display_char).collect()
}

struct Lines<'a> {
    bytes: &'a [u8],
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let mut starts = vec![0];
        starts.extend(
            bytes
                .iter()
                .enumerate()
                .filter_map(|(i, b)| (*b == b'\n').then_some(i + 1)),
        );
        Self { bytes, starts }
    }

    fn position(&self, at: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|&start| start <= at);
        (line, at - self.starts[line - 1] + 1)
    }

    fn excerpt(&self, out: &mut impl Write, line: usize, Span(start, end): Span) -> io::Result<()> {
        let first = self.starts[line - 1];
        let mut last = self
            .starts
            .get(line)
            .map_or(self.bytes.len(), |next| next - 1);
        if last > first && self.bytes[last - 1] == b'\r' && last < self.bytes.len() {
            last -= 1;
        }
        // Bound work even when many errors share one very long source line.
        let at = start.min(last);
        let mut left = first.max(at.saturating_sub(120));
        let mut right = last.min(at + 160);
        let continuation = |i: usize| self.bytes[i] & 0xc0 == 0x80;
        while left > first && continuation(left) {
            left -= 1;
        }
        // Invalid input can contain an arbitrary run of continuation bytes.
        let clip_limit = last.min(right + 3);
        while right < clip_limit && continuation(right) {
            right += 1;
        }
        let mut text = String::new();
        if left > first {
            text.push('…');
        }
        append(&mut text, &self.bytes[left..at]);
        let indent = text.width();
        let until = end.min(right);
        append(&mut text, &self.bytes[at..until]);
        let width = text.width().saturating_sub(indent).max(1);
        append(&mut text, &self.bytes[until..right]);
        if right < last {
            text.push('…');
        }
        writeln!(out, "  | {text}")?;
        writeln!(out, "  | {}{}", " ".repeat(indent), "^".repeat(width))
    }
}

fn append(text: &mut String, bytes: &[u8]) {
    for c in String::from_utf8_lossy(bytes).chars() {
        match c {
            '\t' => text.push_str(&" ".repeat(4 - text.width() % 4)),
            _ => text.push(display_char(c)),
        }
    }
}
