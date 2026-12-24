//! Inherited constraints precede local ones. Only one bracketed list
//! participates in duplicate detection and ASCII ordering at a time.
use super::*;

#[derive(Clone, Default)]
pub(super) struct TextRules(Rc<Vec<Rc<TextRule>>>);

impl TextRule {
    fn key(&self) -> &'static str {
        match self {
            Self::Bytes(..) => "bytes",
            Self::Len(..) => "len",
            Self::Prefix(_) => "prefix",
            Self::Suffix(_) => "suffix",
        }
    }

    fn cost(&self) -> usize {
        match self {
            Self::Bytes(a, b) | Self::Len(a, b) => 3 + ((a.bits() + b.bits()) / 64) as usize,
            Self::Prefix(s) | Self::Suffix(s) => 1 + s.len() / 8,
        }
    }
}
impl TextRules {
    pub(super) fn implies(&self, required: &Self, at: Span, budget: &mut Budget) -> Result<bool> {
        for rule in required.0.iter() {
            let mut found = false;
            for source in self.0.iter() {
                budget.charge_domain(source.cost().saturating_add(rule.cost()), at)?;
                found = match (source.as_ref(), rule.as_ref()) {
                    (TextRule::Bytes(a, b), TextRule::Bytes(lo, hi))
                    | (TextRule::Len(a, b), TextRule::Len(lo, hi)) => lo <= a && b <= hi,
                    (TextRule::Prefix(a), TextRule::Prefix(b)) => a.starts_with(b.as_ref()),
                    (TextRule::Suffix(a), TextRule::Suffix(b)) => a.ends_with(b.as_ref()),
                    _ => false,
                };
                if found {
                    break;
                }
            }
            if !found {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn include(&mut self, other: &Self, at: Span, budget: &mut Budget) -> Result<()> {
        self.refine(&other.0, at, budget)
    }

    pub(super) fn unrestricted(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn refine(
        &mut self,
        rules: &[Rc<TextRule>],
        at: Span,
        budget: &mut Budget,
    ) -> Result<()> {
        budget.charge_domain(self.0.len() + rules.len(), at)?;
        Rc::make_mut(&mut self.0).extend_from_slice(rules);
        Ok(())
    }

    pub(super) fn check(
        &self,
        s: &str,
        name: Option<&str>,
        dest: &str,
        at: Span,
        budget: &mut Budget,
    ) -> Result<()> {
        let mut scalars = None;
        for rule in self.0.iter() {
            budget.charge_domain(rule.cost(), at)?;
            let (wanted, actual) = match rule.as_ref() {
                TextRule::Len(a, b) | TextRule::Bytes(a, b) => {
                    let n = if matches!(rule.as_ref(), TextRule::Bytes(..)) {
                        s.len()
                    } else {
                        *scalars.get_or_insert_with(|| s.chars().count())
                    };
                    let n = BigInt::from(n);
                    if a <= &n && &n <= b {
                        continue;
                    }
                    (format!("{a}..{b}"), n.to_string())
                }
                TextRule::Prefix(p) if s.starts_with(p.as_ref()) => continue,
                TextRule::Suffix(p) if s.ends_with(p.as_ref()) => continue,
                TextRule::Prefix(p) | TextRule::Suffix(p) => (
                    format!("{p:?}"),
                    if s.len() <= 128 {
                        format!("{s:?}")
                    } else {
                        format!("a string of {} UTF-8 bytes", s.len())
                    },
                ),
            };
            let key = rule.key();
            let expected = format!("{}[{key}: {wanted}]", name.unwrap_or("string"));
            return Err(at
                .error(
                    DiagnosticCode::ConstraintViolation,
                    format!("'{dest}' requires {expected}, got {actual}"),
                )
                .with_evidence(dest, expected, actual));
        }
        Ok(())
    }

    pub(super) fn membership(&self, c: &mut Checker<'_>, at: Span, reg: Reg) -> Result<Reg> {
        let mut all = None;
        let mut scalars = None;
        let mut bytes = None;
        for rule in self.0.iter() {
            c.budget.charge_domain(rule.cost(), at)?;
            let test = match rule.as_ref() {
                TextRule::Len(a, b) | TextRule::Bytes(a, b) => {
                    let (op, cache) = if matches!(rule.as_ref(), TextRule::Bytes(..)) {
                        (Op::ByteCount, &mut bytes)
                    } else {
                        (Op::ScalarCount, &mut scalars)
                    };
                    let count = match *cache {
                        Some(r) => r,
                        None => *cache.insert(c.apply(at, op, vec![reg])?),
                    };
                    let lo = c.constant(at, Value::Int(a.clone()))?;
                    let hi = c.constant(at, Value::Int(b.clone()))?;
                    c.apply(at, Op::Between, vec![count, lo, hi])?
                }
                TextRule::Prefix(p) | TextRule::Suffix(p) => {
                    let op = if matches!(rule.as_ref(), TextRule::Prefix(_)) {
                        Op::StartsWith
                    } else {
                        Op::EndsWith
                    };
                    let text = c.constant(at, Value::String(p.clone()))?;
                    c.apply(at, op, vec![reg, text])?
                }
            };
            all = Some(match all {
                None => test,
                Some(old) => c.apply(at, Op::Both, vec![old, test])?,
            });
        }
        match all {
            Some(r) => Ok(r),
            None => c.constant(at, Value::Bool(true)),
        }
    }
}
