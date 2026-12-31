//! Exact finite path model for `odds`. This runs during checking, before
//! either execution engine sees an expression. Choices are modeled in the
//! order they are actually reached, including short-circuited branches.
use crate::{
    BigInt, Diagnostic, DiagnosticCode, Rational, Span,
    ir::{Inst, Program},
    lex::{self, Kind, Token},
    parse::{File, Stmt},
    sampling::Choices,
};

pub(crate) struct Replacement {
    old: Span,
    new: Span,
}

fn problem(at: Span, code: DiagnosticCode, message: &str) -> Diagnostic {
    at.error(code, message)
}

fn declarations(source: &str, tokens: &[&Token<'_>]) -> String {
    let mut result = String::new();
    let mut depth = 0usize;
    let mut start = None;
    for token in tokens {
        if depth == 0 && token.raw == "type" {
            start = Some(token.span.0);
        }
        if token.raw == "{" {
            depth += 1;
        }
        if token.raw == "}" {
            depth = depth.saturating_sub(1);
        }
        if token.raw == ";" && depth == 0 {
            if let Some(begin) = start.take() {
                result.push_str(&source[begin..token.span.1]);
                result.push('\n');
            }
        }
    }
    result
}

fn captures(source: &str, file: &File<'_>, prefix: &str, at: Span) -> String {
    let mut accepted = String::new();
    let entry = file
        .functions
        .iter()
        .find_map(|function| {
            function
                .body
                .as_ref()
                .filter(|body| function.name.1.0 < at.0 && at.0 < body.end.1)
        })
        .or_else(|| {
            file.main
                .filter(|main| main.0 < at.0)
                .and_then(|_| file.entries.iter().find(|entry| at.0 < entry.end.1))
        });
    let Some(entry) = entry else {
        return accepted;
    };
    for statement in &entry.body {
        let Stmt::Bind(false, name, _, value) = statement else {
            continue;
        };
        if value.span.1 >= at.0 {
            continue;
        }
        let binding = format!("let {};", &source[name.1.0..value.span.1]);
        let candidate = format!("{prefix}\nfn main(){{{accepted}{binding}print(true);}}");
        if let Ok(program) = super::check_plain(&candidate) {
            if !program
                .0
                .iter()
                .any(|step| matches!(step.inst, Inst::Draw(_)))
            {
                accepted.push_str(&binding);
            }
        }
    }
    accepted
}

fn model(
    prefix: &str,
    captures: &str,
    block: &str,
    at: Span,
    body_start: usize,
) -> Result<Rational, Diagnostic> {
    let tokens = lex::scan_text(block)
        .map_err(|_| problem(at, DiagnosticCode::InvalidOdds, "invalid odds body"))?;
    let mut depth = 0usize;
    let mut split = 0usize;
    for token in tokens
        .iter()
        .filter(|t| t.kind != Kind::Trivia && t.kind != Kind::End)
    {
        if matches!(token.raw, "{" | "(" | "[") {
            depth += 1;
        }
        if matches!(token.raw, "}" | ")" | "]") {
            depth = depth.saturating_sub(1);
        }
        if token.raw == ";" && depth == 0 {
            split = token.span.1;
        }
    }
    let event = block[split..].trim();
    if event.is_empty() {
        return Err(problem(
            at,
            DiagnosticCode::InvalidOdds,
            "odds requires a Boolean event",
        ));
    }
    let program_source = format!(
        "{prefix}\nfn main(){{{captures}{}let __odds_event:bool={event};print(__odds_event);}}",
        &block[..split]
    );
    let program = super::check_all(program_source.as_bytes()).map_err(|mut errors| {
        let mut error = errors.remove(0);
        if error.code == "UnknownName" || error.code == "UnsupportedExtension" {
            return problem(
                at,
                DiagnosticCode::InvalidOdds,
                "odds cannot capture runtime values or use unsupported extensions",
            );
        }
        let body_offset = prefix.len() + "\nfn main(){".len() + captures.len();
        let event_offset = body_offset + split + "let __odds_event:bool=".len();
        let event_trim = block[split..].len() - block[split..].trim_start().len();
        let remap = |pos: usize| {
            if pos < event_offset {
                body_start + pos.saturating_sub(body_offset)
            } else {
                body_start + split + event_trim + pos - event_offset
            }
        };
        if error.span.0 >= body_offset {
            error.span = Span(remap(error.span.0), remap(error.span.1));
        } else {
            error.span = at;
        }
        error
    })?;
    for step in &program.0 {
        if matches!(step.inst, Inst::Draw(_))
            && !program_source[step.span.0..step.span.1].contains('?')
        {
            return Err(problem(
                at,
                DiagnosticCode::InvalidEffect,
                "implicit random correction is not permitted in odds",
            ));
        }
    }
    let mut result = Rational::from_integer(BigInt::ZERO);
    let mut pending = vec![Vec::<BigInt>::new()];
    let mut paths = 0usize;
    while let Some(ranks) = pending.pop() {
        paths += 1;
        if paths > 100_000 || ranks.len() > 64 {
            return Err(problem(
                at,
                DiagnosticCode::ResourceLimit,
                "odds path budget exceeded",
            ));
        }
        let mut choices = Choices::for_model(ranks.clone());
        let mut output = Vec::new();
        match program.interpret_with(&mut output, &mut choices) {
            Ok(()) => {
                if output != b"true\n" && output != b"false\n" {
                    return Err(problem(
                        at,
                        DiagnosticCode::InvalidOdds,
                        "odds event did not return Boolean",
                    ));
                }
                if output == b"true\n" {
                    let mut weight = Rational::from_integer(BigInt::from(1));
                    for (population, _) in choices.model_visited() {
                        let size = match population {
                            crate::sampling::Population::Bool => BigInt::from(2),
                            crate::sampling::Population::Int(set) => {
                                set.cardinality().unwrap_or_default()
                            }
                        };
                        weight /= Rational::from_integer(size);
                    }
                    result += weight;
                }
            }
            Err(error) if error.to_string() == "ChoiceExhausted" => {
                let population = choices
                    .model_next()
                    .ok_or_else(|| problem(at, DiagnosticCode::InvalidOdds, "unmodeled choice"))?;
                let size = match population {
                    crate::sampling::Population::Bool => BigInt::from(2),
                    crate::sampling::Population::Int(set) => set.cardinality().unwrap_or_default(),
                };
                let count: usize = size.try_into().map_err(|_| {
                    problem(
                        at,
                        DiagnosticCode::ResourceLimit,
                        "odds population exceeds the model budget",
                    )
                })?;
                if count == 0 || count > 100_000 - paths - pending.len() {
                    return Err(problem(
                        at,
                        DiagnosticCode::ResourceLimit,
                        "odds population exceeds the model budget",
                    ));
                }
                for rank in (0..count).rev() {
                    let mut next = ranks.clone();
                    next.push(rank.into());
                    pending.push(next);
                }
            }
            Err(error)
                if matches!(
                    error.to_string().as_str(),
                    "ResourceLimit" | "RecursionLimit"
                ) =>
            {
                return Err(problem(
                    at,
                    DiagnosticCode::ResourceLimit,
                    "odds evaluation budget exceeded",
                ));
            }
            Err(_) => {
                return Err(problem(
                    at,
                    DiagnosticCode::InvalidOdds,
                    "positive-probability odds path failed",
                ));
            }
        }
    }
    Ok(result)
}

pub(crate) fn expand(
    source: &str,
    file: &File<'_>,
) -> Result<(String, Vec<Replacement>), Diagnostic> {
    let scanned = lex::scan_text(source)?;
    let tokens: Vec<_> = scanned
        .iter()
        .filter(|t| t.kind != Kind::Trivia && t.kind != Kind::End)
        .collect();
    let prefix = declarations(source, &tokens);
    let mut ranges = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token.raw != "odds" || tokens.get(i + 1).is_none_or(|next| next.raw != "{") {
            continue;
        }
        let mut depth = 0usize;
        for (j, next) in tokens.iter().enumerate().skip(i + 1) {
            if next.raw == "{" {
                depth += 1;
            }
            if next.raw == "}" {
                depth -= 1;
                if depth == 0 {
                    ranges.push((
                        token.span,
                        tokens[i + 1].span.1,
                        next.span.0,
                        next.span.1,
                        j,
                    ));
                    break;
                }
            }
        }
    }
    let mut result = String::new();
    let mut last = 0usize;
    let mut replacements = Vec::new();
    for (at, start, end, close, _) in ranges {
        if at.0 < last {
            continue;
        }
        let captured = captures(source, file, &prefix, at);
        let probability = model(&prefix, &captured, &source[start..end], at, start)?;
        let text = format!(
            "rational({})/rational({})",
            probability.numer(),
            probability.denom()
        );
        result.push_str(&source[last..at.0]);
        let new_start = result.len();
        result.push_str(&text);
        replacements.push(Replacement {
            old: Span(at.0, close),
            new: Span(new_start, result.len()),
        });
        last = close;
    }
    result.push_str(&source[last..]);
    Ok((result, replacements))
}

fn position(pos: usize, replacements: &[Replacement], end: bool) -> usize {
    let mut delta: isize = 0;
    for replacement in replacements {
        if pos < replacement.new.0 {
            break;
        }
        if pos <= replacement.new.1 {
            return if end {
                replacement.old.1
            } else {
                replacement.old.0
            };
        }
        delta += replacement.old.1 as isize
            - replacement.old.0 as isize
            - (replacement.new.1 as isize - replacement.new.0 as isize);
    }
    pos.saturating_add_signed(delta)
}

fn span(span: Span, replacements: &[Replacement]) -> Span {
    Span(
        position(span.0, replacements, false),
        position(span.1, replacements, true),
    )
}

pub(crate) fn remap_errors(errors: &mut [Diagnostic], replacements: &[Replacement]) {
    for error in errors {
        error.span = span(error.span, replacements);
        for related in &mut error.related {
            related.span = span(related.span, replacements);
        }
    }
}

pub(crate) fn remap_program(program: &mut Program, replacements: &[Replacement]) {
    for step in &mut program.0 {
        step.span = span(step.span, replacements);
    }
}
