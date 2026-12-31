//! Exact finite path model for `odds`. This runs during checking, before
//! either execution engine sees an expression. Choices are modeled in the
//! order they are actually reached, including short-circuited branches.
use crate::{
    BigInt, Diagnostic, DiagnosticCode, Rational, Span,
    ir::{Inst, Program},
    lex::{self, Kind, Token},
    parse::{Expr, File, Node, Stmt},
    sampling::Choices,
};
use std::collections::{HashMap, HashSet};

pub(crate) struct Replacement {
    old: Span,
    new: Span,
}

fn problem(at: Span, code: DiagnosticCode, message: &str) -> Diagnostic {
    at.error(code, message)
}

fn declarations<'a>(
    source: &str,
    tokens: &[&Token<'_>],
    file: &File<'a>,
    block: &str,
) -> (String, Vec<(&'a str, Span)>) {
    let mut result = String::new();
    let mut depth = 0usize;
    let mut start = None;
    let mut contains_odds = false;
    for token in tokens {
        if depth == 0 && token.raw == "type" {
            start = Some(token.span.0);
            contains_odds = false;
        }
        if start.is_some() && token.raw == "odds" {
            contains_odds = true;
        }
        if token.raw == "{" {
            depth += 1;
        }
        if token.raw == "}" {
            depth = depth.saturating_sub(1);
        }
        if token.raw == ";" && depth == 0 {
            if let Some(begin) = start.take() {
                if !contains_odds {
                    result.push_str(&source[begin..token.span.1]);
                    result.push('\n');
                }
            }
        }
    }
    let mut candidates = Vec::new();
    for function in &file.functions {
        let Some(body) = &function.body else { continue };
        let Some(start) = tokens
            .windows(2)
            .find(|pair| pair[0].raw == "fn" && pair[1].span == function.name.1)
            .map(|pair| pair[0].span.0)
        else {
            continue;
        };
        candidates.push((function.name.0, Span(start, body.end.1)));
    }
    let mut reachable = HashSet::new();
    let mut text = block.to_owned();
    loop {
        let mut changed = false;
        for &(name, span) in &candidates {
            if !reachable.contains(name) && calls(&text, name) {
                reachable.insert(name);
                text.push_str(&source[span.0..span.1]);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut helpers = Vec::new();
    for (name, span) in candidates {
        if !reachable.contains(name) {
            continue;
        }
        let from = result.len();
        result.push_str(&source[span.0..span.1]);
        helpers.push((name, Span(from, result.len())));
        result.push('\n');
    }
    (result, helpers)
}

fn calls(text: &str, name: &str) -> bool {
    lex::scan_text(text).is_ok_and(|tokens| {
        tokens
            .iter()
            .filter(|token| token.kind != Kind::Trivia)
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| pair[0].raw == name && pair[1].raw == "(")
    })
}

fn reachable_helpers<'a>(
    prefix: &str,
    helpers: &[(&'a str, Span)],
    body: &str,
) -> HashSet<&'a str> {
    let mut reachable = HashSet::new();
    let mut text = body.to_owned();
    loop {
        let mut changed = false;
        for &(name, span) in helpers {
            if !reachable.contains(name) && calls(&text, name) {
                reachable.insert(name);
                text.push_str(&prefix[span.0..span.1]);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    reachable
}

fn braces_before(tokens: &[&Token<'_>], pos: usize) -> Vec<usize> {
    let mut braces = Vec::new();
    for token in tokens.iter().take_while(|token| token.span.0 < pos) {
        match token.raw {
            "{" => braces.push(token.span.0),
            "}" => {
                braces.pop();
            }
            _ => {}
        }
    }
    braces
}

fn active_loop_names<'a>(tokens: &[&'a Token<'a>], active: &[usize]) -> HashSet<&'a str> {
    let mut names = HashSet::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.raw != "for" || tokens.get(index + 1).is_none_or(|next| next.raw != "(") {
            continue;
        }
        let Some(name) = tokens.get(index + 2) else {
            continue;
        };
        let mut depth = 0usize;
        for (offset, next) in tokens.iter().enumerate().skip(index + 1) {
            match next.raw {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        if tokens
                            .get(offset + 1)
                            .is_some_and(|brace| brace.raw == "{" && active.contains(&brace.span.0))
                        {
                            names.insert(name.raw);
                        }
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    names
}

fn bindings<'a>(statements: &'a [Stmt<'a>], found: &mut Vec<(&'a str, bool, Span, Span)>) {
    for statement in statements {
        match statement {
            Stmt::Bind(mutable, name, _, value) => {
                found.push((name.0, *mutable, name.1, value.span));
            }
            Stmt::If(_, arms) => {
                for arm in arms {
                    bindings(&arm.body, found);
                }
            }
            Stmt::For(_, _, _, body) => bindings(body, found),
            _ => {}
        }
    }
}

fn helper_has_effect(statements: &[Stmt<'_>]) -> bool {
    statements.iter().any(|statement| match statement {
        Stmt::Bind(true, ..) | Stmt::Set(..) | Stmt::Update(..) => true,
        Stmt::Call(name, _) => name.0 == "print",
        Stmt::If(_, arms) => arms.iter().any(|arm| helper_has_effect(&arm.body)),
        Stmt::For(_, _, _, body) => helper_has_effect(body),
        _ => false,
    })
}

fn event_split(block: &str) -> Result<usize, Diagnostic> {
    let tokens = lex::scan_text(block)?;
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
    Ok(split)
}

fn blocked_read(
    expr: &Expr<'_>,
    source: &str,
    blocked: &HashSet<&str>,
    locals: &HashSet<&str>,
    depth: usize,
) -> bool {
    match &expr.node {
        Node::Read(name) => blocked.contains(name.0) && !locals.contains(name.0),
        Node::Draw(..) | Node::Lit(_) | Node::Metadata(..) => false,
        Node::Unsupported(_, "odds", _) => {
            if depth >= 64 {
                return true;
            }
            let expression = &source[expr.span.0..expr.span.1];
            expression.find('{').is_none_or(|open| {
                expression.rfind('}').is_none_or(|close| {
                    blocked_reads(&expression[open + 1..close], blocked, locals, depth + 1)
                        .unwrap_or(true)
                })
            })
        }
        Node::Array(elements) | Node::Apply(_, _, elements) | Node::Unsupported(_, _, elements) => {
            elements
                .iter()
                .any(|e| blocked_read(e, source, blocked, locals, depth))
        }
        Node::Record(entries) => entries
            .iter()
            .any(|(_, e)| blocked_read(e, source, blocked, locals, depth)),
        Node::Select(value, _, _) | Node::Membership(_, value, _) => {
            blocked_read(value, source, blocked, locals, depth)
        }
        Node::Call(_, args) => args
            .iter()
            .any(|e| blocked_read(e, source, blocked, locals, depth)),
        Node::Logic { terms, .. } => terms
            .iter()
            .any(|e| blocked_read(e, source, blocked, locals, depth)),
    }
}

fn blocked_reads(
    block: &str,
    blocked: &HashSet<&str>,
    outer_locals: &HashSet<&str>,
    depth: usize,
) -> Result<bool, Diagnostic> {
    let split = event_split(block)?;
    let event = block[split..].trim();
    let synthetic = format!(
        "fn main(){{{}let __odds_event:bool={event};}}",
        &block[..split]
    );
    let tokens = lex::scan_text(&synthetic)?;
    let parsed = crate::parse::file(&tokens)?;
    let mut locals = outer_locals.clone();
    for statement in &parsed.entries[0].body {
        if let Stmt::Bind(_, name, _, expr) = statement {
            if blocked_read(expr, &synthetic, blocked, &locals, depth) {
                return Ok(true);
            }
            locals.insert(name.0);
        }
    }
    Ok(false)
}

fn closed_binding(
    candidate: &str,
    binding_start: usize,
    binding: &str,
    helpers: &[(&str, Span)],
) -> Option<String> {
    let (expanded, replacements) = if candidate.contains("odds") {
        let tokens = lex::scan_text(candidate).ok()?;
        let file = crate::parse::file(&tokens).ok()?;
        expand(candidate, &file).ok()?
    } else {
        (candidate.to_owned(), Vec::new())
    };
    let mut program = super::check_plain(&expanded).ok()?;
    remap_program(&mut program, &replacements);
    if program.0.iter().any(|step| {
        matches!(step.inst, Inst::Draw(_))
            && !helpers
                .iter()
                .any(|(_, span)| span.0 <= step.span.0 && step.span.0 < span.1)
    }) {
        return None;
    }
    let end = binding_start + binding.len();
    let mut rewritten = String::new();
    let mut last = binding_start;
    for replacement in replacements {
        if replacement.old.0 < binding_start || replacement.old.1 > end {
            continue;
        }
        rewritten.push_str(&binding[last - binding_start..replacement.old.0 - binding_start]);
        rewritten.push_str(&expanded[replacement.new.0..replacement.new.1]);
        last = replacement.old.1;
    }
    rewritten.push_str(&binding[last - binding_start..]);
    Some(rewritten)
}

fn captures(
    source: &str,
    file: &File<'_>,
    prefix: &str,
    helpers: &[(&str, Span)],
    tokens: &[&Token<'_>],
    current: (Span, &str),
    closed_cache: &mut HashMap<usize, String>,
) -> Result<(String, usize), Diagnostic> {
    let (at, block) = current;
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
        return Ok((accepted, 0));
    };
    let active = braces_before(tokens, at.0);
    let mut found = Vec::new();
    bindings(&entry.body, &mut found);
    found.sort_by_key(|(_, _, name, _)| name.0);
    let mut depth = 0;
    let mut blocked: HashSet<&str> = entry.parameters.iter().map(|name| name.0).collect();
    blocked.extend(active_loop_names(tokens, &active));
    for (name, mutable, name_span, value_span) in found {
        if value_span.1 >= at.0 {
            continue;
        }
        let scope = braces_before(tokens, name_span.0);
        if scope.is_empty() || !active.starts_with(&scope) {
            continue;
        }
        let nested = scope.len() - 1;
        let opening = "if(true){".repeat(nested.saturating_sub(depth));
        if let Some(modeled_binding) = closed_cache.get(&name_span.0) {
            accepted.push_str(&opening);
            accepted.push_str(modeled_binding);
            depth = nested;
            blocked.remove(name);
            continue;
        }
        let binding = format!("let {};", &source[name_span.0..value_span.1]);
        let candidate = format!(
            "{prefix}\nfn main(){{{accepted}{opening}{binding}print(true);{}}}",
            "}".repeat(nested)
        );
        let helper_call = file
            .functions
            .iter()
            .any(|function| calls(&binding, function.name.0));
        let modeled = (!mutable && !helper_call)
            .then(|| {
                let binding_start =
                    prefix.len() + "\nfn main(){".len() + accepted.len() + opening.len();
                closed_binding(&candidate, binding_start, &binding, helpers)
            })
            .flatten();
        if let Some(modeled_binding) = modeled {
            accepted.push_str(&opening);
            accepted.push_str(&modeled_binding);
            closed_cache.insert(name_span.0, modeled_binding);
            depth = nested;
            blocked.remove(name);
        } else {
            blocked.insert(name);
        }
    }
    if blocked_reads(block, &blocked, &HashSet::new(), 0).unwrap_or(true) {
        return Err(problem(
            at,
            DiagnosticCode::InvalidOdds,
            "odds cannot capture runtime values",
        ));
    }
    Ok((accepted, depth))
}

fn model(
    prefix: &str,
    helpers: &[(&str, Span)],
    captures: &str,
    capture_depth: usize,
    block: &str,
    at: Span,
    body_start: usize,
) -> Result<Rational, Diagnostic> {
    let split = event_split(block)
        .map_err(|_| problem(at, DiagnosticCode::InvalidOdds, "invalid odds body"))?;
    let event = block[split..].trim();
    if event.is_empty() {
        return Err(problem(
            at,
            DiagnosticCode::InvalidOdds,
            "odds requires a Boolean event",
        ));
    }
    let names = format!("{captures}{block}");
    let occupied = lex::scan_text(&names)
        .map_err(|_| problem(at, DiagnosticCode::InvalidOdds, "invalid odds body"))?;
    let mut event_name = "__odds_event".to_owned();
    while occupied.iter().any(|token| token.raw == event_name) {
        event_name.push('_');
    }
    let program_source = format!(
        "{prefix}\nfn main(){{{captures}{}let {event_name}:bool={event};print({event_name});{}}}",
        &block[..split],
        "}".repeat(capture_depth)
    );
    let program = super::check_all(program_source.as_bytes()).map_err(|mut errors| {
        let mut error = errors.remove(0);
        let body_offset = prefix.len() + "\nfn main(){".len() + captures.len();
        let event_offset = body_offset + split + format!("let {event_name}:bool=").len();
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
    let reachable = reachable_helpers(prefix, helpers, &format!("{captures}{block}"));
    for step in &program.0 {
        let helper = helpers
            .iter()
            .find(|(_, span)| span.0 <= step.span.0 && step.span.0 < span.1);
        if matches!(step.inst, Inst::Draw(_))
            && helper.is_some_and(|(name, _)| reachable.contains(name))
        {
            return Err(problem(
                at,
                DiagnosticCode::InvalidEffect,
                "odds helper cannot hide a draw or random correction",
            ));
        }
        if matches!(step.inst, Inst::Draw(_))
            && helper.is_none()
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
            Err(error) => {
                return Err(problem(
                    at,
                    DiagnosticCode::InvalidOdds,
                    &format!("positive-probability odds path failed at ranks {ranks:?}: {error}"),
                ));
            }
        }
    }
    Ok(result)
}

fn ranges(tokens: &[&Token<'_>]) -> Vec<(Span, usize, usize, usize)> {
    let mut ranges = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token.raw != "odds" || tokens.get(i + 1).is_none_or(|next| next.raw != "{") {
            continue;
        }
        let mut depth = 0usize;
        for next in tokens.iter().skip(i + 1) {
            if next.raw == "{" {
                depth += 1;
            }
            if next.raw == "}" {
                depth -= 1;
                if depth == 0 {
                    ranges.push((token.span, tokens[i + 1].span.1, next.span.0, next.span.1));
                    break;
                }
            }
        }
    }
    ranges
}

pub(crate) fn erase(source: &str) -> Result<(String, Vec<Replacement>), Diagnostic> {
    let scanned = lex::scan_text(source)?;
    let tokens: Vec<_> = scanned
        .iter()
        .filter(|t| t.kind != Kind::Trivia && t.kind != Kind::End)
        .collect();
    let mut result = String::new();
    let mut last = 0;
    let mut replacements = Vec::new();
    for (at, _, _, close) in ranges(&tokens) {
        if at.0 < last {
            continue;
        }
        result.push_str(&source[last..at.0]);
        let start = result.len();
        result.push_str("rational(0)");
        replacements.push(Replacement {
            old: Span(at.0, close),
            new: Span(start, result.len()),
        });
        last = close;
    }
    result.push_str(&source[last..]);
    Ok((result, replacements))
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
    let mut result = String::new();
    let mut last = 0usize;
    let mut replacements = Vec::new();
    let mut closed_cache = HashMap::new();
    for (at, start, end, close) in ranges(&tokens) {
        if at.0 < last {
            continue;
        }
        let (prefix, helpers) = declarations(source, &tokens, file, &source[start..end]);
        if file.functions.iter().any(|function| {
            helpers.iter().any(|(name, _)| *name == function.name.0)
                && function
                    .body
                    .as_ref()
                    .is_some_and(|body| helper_has_effect(&body.body))
        }) {
            return Err(problem(
                at,
                DiagnosticCode::InvalidEffect,
                "odds helper cannot mutate values or produce output",
            ));
        }
        if file.functions.iter().any(|function| {
            function.body.as_ref().is_some_and(|body| {
                function.name.1.0 < at.0
                    && at.0 < body.end.1
                    && helpers.iter().any(|(name, _)| *name == function.name.0)
            })
        }) {
            return Err(problem(
                at,
                DiagnosticCode::ResourceLimit,
                "recursive odds helper cannot be modeled",
            ));
        }
        let (captured, depth) = captures(
            source,
            file,
            &prefix,
            &helpers,
            &tokens,
            (at, &source[start..end]),
            &mut closed_cache,
        )?;
        let probability = model(
            &prefix,
            &helpers,
            &captured,
            depth,
            &source[start..end],
            at,
            start,
        )
        .map_err(|error| {
            if error.code == "UnknownType"
                && file
                    .decls
                    .iter()
                    .any(|decl| error.message.contains(&format!("'{}'", decl.name.0)))
            {
                problem(
                    at,
                    DiagnosticCode::InvalidOdds,
                    "odds depends on a type with an unmodeled probability predicate",
                )
            } else {
                error
            }
        })?;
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
        if pos == replacement.new.0 {
            return replacement.old.0;
        }
        if pos < replacement.new.1 || (end && pos == replacement.new.1) {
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
