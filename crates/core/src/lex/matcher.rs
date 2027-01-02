//! Bounded Thompson-NFA evaluation for the language's regular pattern subset.
use super::{Pattern, PatternAtom, PatternPart, Repetition};
use std::sync::Arc;

const MAX_STATES: usize = 16_384;
const MAX_WORK: usize = 4_194_304;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatternLimit;

#[derive(Clone)]
enum Node {
    Atom(Arc<PatternAtom>),
    Concat(usize, usize),
    Alternative(usize, usize),
    Repeat(usize, Repetition),
}

#[derive(Default)]
struct Frame {
    terms: Vec<usize>,
    alternatives: Vec<usize>,
}

fn combine(nodes: &mut Vec<Node>, items: Vec<usize>, concat: bool) -> Result<usize, PatternLimit> {
    let mut items = items.into_iter();
    let mut first = items.next().ok_or(PatternLimit)?;
    for next in items {
        nodes.push(if concat {
            Node::Concat(first, next)
        } else {
            Node::Alternative(first, next)
        });
        first = nodes.len() - 1;
    }
    Ok(first)
}

fn finish(frame: Frame, nodes: &mut Vec<Node>) -> Result<usize, PatternLimit> {
    let final_branch = combine(nodes, frame.terms, true)?;
    let mut choices = frame.alternatives;
    choices.push(final_branch);
    combine(nodes, choices, false)
}

fn tree(pattern: &Pattern, work: &mut usize) -> Result<(Vec<Node>, usize), PatternLimit> {
    if pattern.parts.len() > MAX_STATES {
        return Err(PatternLimit);
    }
    let mut nodes = Vec::new();
    let mut frames = vec![Frame::default()];
    let mut complexity = 0usize;
    for part in &pattern.parts {
        let cost = match part {
            PatternPart::Atom(PatternAtom::Class { ranges, .. }) => {
                1usize.saturating_add(ranges.len())
            }
            PatternPart::Repeat(repeat) => 1usize
                .saturating_add(repeat.min.len())
                .saturating_add(repeat.max.as_ref().map_or(0, String::len)),
            _ => 1,
        };
        complexity = complexity.checked_add(cost).ok_or(PatternLimit)?;
        *work = work.checked_sub(cost).ok_or(PatternLimit)?;
        if complexity > MAX_STATES {
            return Err(PatternLimit);
        }
        match part {
            PatternPart::Atom(atom) => {
                nodes.push(Node::Atom(Arc::new(atom.clone())));
                frames
                    .last_mut()
                    .ok_or(PatternLimit)?
                    .terms
                    .push(nodes.len() - 1);
            }
            PatternPart::GroupStart => frames.push(Frame::default()),
            PatternPart::GroupEnd => {
                if frames.len() <= 1 {
                    return Err(PatternLimit);
                }
                let child = finish(frames.pop().ok_or(PatternLimit)?, &mut nodes)?;
                frames.last_mut().ok_or(PatternLimit)?.terms.push(child);
            }
            PatternPart::Alternative => {
                let frame = frames.last_mut().ok_or(PatternLimit)?;
                let branch = combine(&mut nodes, std::mem::take(&mut frame.terms), true)?;
                frame.alternatives.push(branch);
            }
            PatternPart::Repeat(repeat) => {
                let terms = &mut frames.last_mut().ok_or(PatternLimit)?.terms;
                let child = terms.pop().ok_or(PatternLimit)?;
                nodes.push(Node::Repeat(child, repeat.clone()));
                terms.push(nodes.len() - 1);
            }
        }
        if nodes.len() > MAX_STATES {
            return Err(PatternLimit);
        }
    }
    if frames.len() != 1 {
        return Err(PatternLimit);
    }
    let root = finish(frames.pop().ok_or(PatternLimit)?, &mut nodes)?;
    if nodes.len() > MAX_STATES {
        return Err(PatternLimit);
    }
    Ok((nodes, root))
}

#[derive(Clone)]
enum State {
    Accept,
    Consume(Arc<PatternAtom>, usize),
    Split(usize, usize),
}

pub(crate) struct CompiledPattern {
    states: Vec<State>,
    start: usize,
    cost: usize,
}

enum Task {
    Eval(usize),
    AlternativeRight(usize, usize),
    AlternativeJoin(usize),
    Optional(usize),
    OptionalJoin(usize),
    Star(usize),
    StarJoin(usize),
}

fn compile(pattern: &Pattern, work: &mut usize) -> Result<(Vec<State>, usize), PatternLimit> {
    let (nodes, root) = tree(pattern, work)?;
    let mut states = vec![State::Accept];
    let mut tasks = vec![Task::Eval(root)];
    let mut next = 0;
    while let Some(task) = tasks.pop() {
        *work = work.checked_sub(1).ok_or(PatternLimit)?;
        if states.len() >= MAX_STATES {
            return Err(PatternLimit);
        }
        match task {
            Task::Eval(id) => match &nodes[id] {
                Node::Atom(atom) => {
                    states.push(State::Consume(atom.clone(), next));
                    next = states.len() - 1;
                }
                Node::Concat(left, right) => {
                    tasks.push(Task::Eval(*left));
                    tasks.push(Task::Eval(*right));
                }
                Node::Alternative(left, right) => {
                    tasks.push(Task::AlternativeRight(*right, next));
                    tasks.push(Task::Eval(*left));
                }
                Node::Repeat(child, repeat) => {
                    let min = repeat.min.parse::<usize>().map_err(|_| PatternLimit)?;
                    let max = repeat
                        .max
                        .as_ref()
                        .map(|s| s.parse::<usize>())
                        .transpose()
                        .map_err(|_| PatternLimit)?;
                    if min > MAX_STATES || max.is_some_and(|n| n > MAX_STATES) {
                        return Err(PatternLimit);
                    }
                    if max.is_some_and(|n| n < min)
                        || tasks
                            .len()
                            .saturating_add(max.unwrap_or(min).saturating_add(1))
                            > MAX_STATES * 2
                    {
                        return Err(PatternLimit);
                    }
                    for _ in 0..min {
                        tasks.push(Task::Eval(*child));
                    }
                    if let Some(max) = max {
                        for _ in min..max {
                            tasks.push(Task::Optional(*child));
                        }
                    } else {
                        tasks.push(Task::Star(*child));
                    }
                }
            },
            Task::AlternativeRight(right, continuation) => {
                let left = next;
                next = continuation;
                tasks.push(Task::AlternativeJoin(left));
                tasks.push(Task::Eval(right));
            }
            Task::AlternativeJoin(left) => {
                states.push(State::Split(left, next));
                next = states.len() - 1;
            }
            Task::Optional(child) => {
                tasks.push(Task::OptionalJoin(next));
                tasks.push(Task::Eval(child));
            }
            Task::OptionalJoin(continuation) => {
                states.push(State::Split(next, continuation));
                next = states.len() - 1;
            }
            Task::Star(child) => {
                states.push(State::Split(usize::MAX, next));
                let split = states.len() - 1;
                next = split;
                tasks.push(Task::StarJoin(split));
                tasks.push(Task::Eval(child));
            }
            Task::StarJoin(split) => {
                if let State::Split(child, _) = &mut states[split] {
                    *child = next;
                }
                next = split;
            }
        }
    }
    Ok((states, next))
}

fn closure(
    states: &[State],
    start: usize,
    seen: &mut [usize],
    generation: usize,
    output: &mut Vec<usize>,
    work: &mut usize,
) -> Result<(), PatternLimit> {
    let mut pending = vec![start];
    while let Some(id) = pending.pop() {
        *work = work.checked_sub(1).ok_or(PatternLimit)?;
        if std::mem::replace(&mut seen[id], generation) == generation {
            continue;
        }
        match states[id] {
            State::Split(left, right) => {
                pending.push(left);
                pending.push(right);
            }
            State::Accept | State::Consume(..) => output.push(id),
        }
    }
    Ok(())
}

fn accepts(atom: &PatternAtom, ch: char) -> bool {
    match atom {
        PatternAtom::Literal(expected) => *expected == ch,
        PatternAtom::Any => true,
        PatternAtom::Class { negated, ranges } => {
            *negated ^ ranges.iter().any(|(lo, hi)| *lo <= ch && ch <= *hi)
        }
    }
}

impl Pattern {
    pub(crate) fn compile_for_runtime(&self) -> Result<CompiledPattern, PatternLimit> {
        let mut work = MAX_WORK;
        let (states, start) = compile(self, &mut work)?;
        Ok(CompiledPattern {
            states,
            start,
            cost: MAX_WORK - work,
        })
    }
    /// Match the complete Unicode scalar sequence. Exhausting the work or
    /// state limit returns an incomplete result rather than a mismatch.
    pub fn is_match(&self, text: &str) -> Result<bool, PatternLimit> {
        let mut work = MAX_WORK;
        self.match_with_budget(text, &mut work)
    }

    pub(crate) fn match_with_budget(
        &self,
        text: &str,
        work: &mut usize,
    ) -> Result<bool, PatternLimit> {
        let (states, start) = compile(self, work)?;
        match_states(&states, start, text, work)
    }
}

impl CompiledPattern {
    pub(crate) fn is_match(&self, text: &str) -> Result<bool, PatternLimit> {
        let mut work = MAX_WORK.checked_sub(self.cost).ok_or(PatternLimit)?;
        match_states(&self.states, self.start, text, &mut work)
    }
}

fn match_states(
    states: &[State],
    start: usize,
    text: &str,
    work: &mut usize,
) -> Result<bool, PatternLimit> {
    let mut active = Vec::new();
    let mut seen = vec![0; states.len()];
    let mut generation = 1;
    closure(states, start, &mut seen, generation, &mut active, work)?;
    for ch in text.chars() {
        let mut next = Vec::new();
        generation += 1;
        for id in active {
            if let State::Consume(atom, target) = &states[id] {
                let cost = match atom.as_ref() {
                    PatternAtom::Class { ranges, .. } => 1 + ranges.len(),
                    _ => 1,
                };
                *work = work.checked_sub(cost).ok_or(PatternLimit)?;
                if accepts(atom, ch) {
                    closure(states, *target, &mut seen, generation, &mut next, work)?;
                }
            }
        }
        if next.is_empty() {
            return Ok(false);
        }
        active = next;
    }
    Ok(active.iter().any(|&id| matches!(states[id], State::Accept)))
}

#[cfg(test)]
mod tests {
    use crate::{Kind, Pattern, PatternLimit, scan};

    fn pattern(body: &str) -> Pattern {
        let source = format!("type S is string[pattern:/{body}/];");
        scan(source.as_bytes())
            .unwrap()
            .into_iter()
            .find_map(|token| match token.kind {
                Kind::Pattern(pattern) => Some(pattern),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn matches_the_whole_unicode_sequence_without_search_order_dependence() {
        for (expression, text, expected) in [
            ("a(b|c)*d", "abcbcd", true),
            ("a(b|c)*d", "xabcd", false),
            ("(a|ab)b", "abb", true),
            ("(ab|a)b", "ab", true),
            ("(a?)*b", "b", true),
            ("(a?)*b", "aaab", true),
            ("(a?)*b", "aaa", false),
            ("[^a-z]+", "猫🌙", true),
            ("[^a-z]+", "猫a", false),
            ("^.{2}$", "🌙\n", true),
            ("a{2,4}", "aaa", true),
            ("a{2,4}", "aaaaa", false),
            ("(ab){2,3}", "ababab", true),
            ("(ab){2,}", "ab", false),
            ("a{0}", "", true),
        ] {
            assert_eq!(
                pattern(expression).is_match(text),
                Ok(expected),
                "/{expression}/ {text:?}"
            );
        }
    }

    #[test]
    fn excessive_repetitions_and_work_are_incomplete() {
        assert_eq!(
            pattern("a{999999999999999999999}").is_match("a"),
            Err(PatternLimit)
        );
        assert_eq!(
            pattern("a*").is_match(&"a".repeat(5_000_000)),
            Err(PatternLimit)
        );
        assert_eq!(pattern("(a|aa)*b").is_match(&"a".repeat(2_000)), Ok(false));
    }

    #[test]
    fn compiled_pattern_preserves_match_and_work_limits() {
        for expression in ["a*", "(ab|c){1,3}", "[^a-z]+"] {
            let pattern = pattern(expression);
            let compiled = pattern.compile_for_runtime().unwrap();
            for text in ["", "abc", "猫🌙", &"a".repeat(1_500_000)] {
                assert_eq!(
                    compiled.is_match(text),
                    pattern.is_match(text),
                    "{expression}"
                );
            }
        }
        assert!(
            pattern("a{999999999999999999999}")
                .compile_for_runtime()
                .is_err()
        );
    }

    #[test]
    fn manually_constructed_invalid_representation_does_not_panic() {
        let mut parsed = pattern("a");
        parsed.parts.clear();
        assert_eq!(parsed.is_match(""), Err(PatternLimit));
    }
}
