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
            Self::CharsExpr(_) | Self::Chars(..) => "chars",
            Self::Pattern(_) => "pattern",
            Self::Unique(_) | Self::Sorted(_) => unreachable!("array rule in string domain"),
        }
    }

    fn cost(&self) -> usize {
        match self {
            Self::Bytes(a, b) | Self::Len(a, b) => 3 + ((a.bits() + b.bits()) / 64) as usize,
            Self::Prefix(s) | Self::Suffix(s) => 1 + s.len() / 8,
            Self::Chars(set, _) => set.cost(),
            Self::CharsExpr(_) => 1,
            Self::Pattern(pattern) => 1 + pattern.source.len() / 8,
            Self::Unique(_) | Self::Sorted(_) => unreachable!("array rule in string domain"),
        }
    }
}
impl TextRules {
    pub(super) fn finite_evidence(&self) -> (Option<BigInt>, Option<Arc<IntegerSet>>) {
        let mut length = None;
        let mut alphabet: Option<Arc<IntegerSet>> = None;
        for rule in self.0.iter() {
            match rule.as_ref() {
                TextRule::Len(_, hi) | TextRule::Bytes(_, hi) => {
                    length =
                        Some(length.map_or_else(|| hi.clone(), |old: BigInt| old.min(hi.clone())));
                }
                TextRule::Chars(chars, _) => {
                    alphabet = Some(Arc::new(
                        alphabet
                            .map_or_else(|| chars.as_ref().clone(), |old| old.intersection(chars)),
                    ));
                }
                _ => {}
            }
        }
        (length, alphabet)
    }

    pub(super) fn from_rules(rules: &[Rc<TextRule>]) -> Self {
        Self(Rc::new(rules.to_vec()))
    }
    pub(super) fn has_pattern(&self) -> bool {
        self.0
            .iter()
            .any(|rule| matches!(rule.as_ref(), TextRule::Pattern(_)))
    }
    pub(super) fn same_structure(&self, other: &Self) -> bool {
        let keys = |rules: &Self| {
            let mut keys = rules
                .0
                .iter()
                .map(|rule| match rule.as_ref() {
                    TextRule::Bytes(a, b) => format!("bytes:{a}:{b}"),
                    TextRule::Len(a, b) => format!("len:{a}:{b}"),
                    TextRule::Prefix(s) => format!("prefix:{s:?}"),
                    TextRule::Suffix(s) => format!("suffix:{s:?}"),
                    TextRule::CharsExpr(expr) => format!("chars:{}", expr.key()),
                    TextRule::Chars(_, key) => format!("chars:{key}"),
                    TextRule::Pattern(pattern) => format!("pattern:{:?}", pattern.source),
                    TextRule::Unique(_) | TextRule::Sorted(_) => {
                        unreachable!("array rule in string domain")
                    }
                })
                .collect::<Vec<_>>();
            keys.sort();
            keys
        };
        keys(self) == keys(other)
    }

    pub(super) fn implies(&self, required: &Self, at: Span, budget: &mut Budget) -> Result<bool> {
        for rule in required.0.iter() {
            budget.charge_domain(1, at)?;
            if matches!(rule.as_ref(), TextRule::Prefix(s) | TextRule::Suffix(s) if s.is_empty()) {
                continue;
            }
            let (mut lower, mut upper) = (false, false);
            let mut found = false;
            for source in self.0.iter() {
                budget.charge_domain(source.cost().saturating_add(rule.cost()), at)?;
                found = match (source.as_ref(), rule.as_ref()) {
                    (TextRule::Bytes(a, b), TextRule::Bytes(lo, hi))
                    | (TextRule::Len(a, b), TextRule::Len(lo, hi)) => {
                        lower |= lo <= a;
                        upper |= b <= hi;
                        lower && upper
                    }
                    (TextRule::Prefix(a), TextRule::Prefix(b)) => a.starts_with(b.as_ref()),
                    (TextRule::Suffix(a), TextRule::Suffix(b)) => a.ends_with(b.as_ref()),
                    (TextRule::Chars(a, _), TextRule::Chars(b, _)) => {
                        let outside = a.difference(b);
                        !outside.inverted() && outside.minimum().is_none()
                    }
                    (TextRule::Pattern(a), TextRule::Pattern(b)) => a.source == b.source,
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

    // An exact byte count prevents a longer string with the same prefix.
    pub(super) fn literal(s: &Arc<str>) -> Self {
        let bytes = BigInt::from(s.len());
        Self(Rc::new(vec![
            Rc::new(TextRule::Bytes(bytes.clone(), bytes)),
            Rc::new(TextRule::Prefix(s.clone())),
        ]))
    }

    // Check only contradictions between rules of the same kind.
    pub(super) fn disjoint(&self, other: &Self, at: Span, budget: &mut Budget) -> Result<bool> {
        for rule in other.0.iter() {
            budget.charge_domain(1, at)?;
            if matches!(rule.as_ref(), TextRule::Bytes(a, b) | TextRule::Len(a, b) if a > b) {
                return Ok(true);
            }
            for source in self.0.iter() {
                budget.charge_domain(source.cost().saturating_add(rule.cost()), at)?;
                let conflict = match (source.as_ref(), rule.as_ref()) {
                    (TextRule::Bytes(a, b), TextRule::Bytes(lo, hi))
                    | (TextRule::Len(a, b), TextRule::Len(lo, hi)) => b < lo || hi < a,
                    (TextRule::Prefix(a), TextRule::Prefix(b)) => {
                        !a.starts_with(b.as_ref()) && !b.starts_with(a.as_ref())
                    }
                    (TextRule::Suffix(a), TextRule::Suffix(b)) => {
                        !a.ends_with(b.as_ref()) && !b.ends_with(a.as_ref())
                    }
                    _ => false,
                };
                if conflict {
                    return Ok(true);
                }
            }
        }
        Ok(false)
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
                TextRule::Chars(set, _) => {
                    let mut bad = None;
                    for ch in s.chars() {
                        budget.charge_domain(set.cost(), at)?;
                        if !set.contains(&scalar_rank(ch)) {
                            bad = Some(ch);
                            break;
                        }
                    }
                    let Some(ch) = bad else { continue };
                    (set.to_string(), format!("{ch:?}"))
                }
                TextRule::CharsExpr(_) => {
                    unreachable!("character domains are resolved before checking")
                }
                TextRule::Pattern(pattern) => {
                    if budget.match_pattern(pattern, s, at)? {
                        continue;
                    }
                    (
                        format!("/{}/", pattern.source),
                        if s.len() <= 128 {
                            format!("{s:?}")
                        } else {
                            format!("a string of {} UTF-8 bytes", s.len())
                        },
                    )
                }
                TextRule::Unique(_) | TextRule::Sorted(_) => {
                    unreachable!("array rule in string domain")
                }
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

    pub(super) fn membership(
        &self,
        c: &mut Checker<'_>,
        at: Span,
        value: Candidate<'_>,
    ) -> Result<Reg> {
        let reg = value.id;
        let mut all = None;
        let mut scalars = None;
        let mut bytes = None;
        for rule in self.0.iter() {
            c.budget.charge_domain(rule.cost(), at)?;
            if let TextRule::Pattern(pattern) = rule.as_ref() {
                all = Some(Self::pattern_membership(c, at, value, pattern, all)?);
                continue;
            }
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
                TextRule::Chars(set, _) => {
                    let mut encoded = if set.inverted() {
                        "1".to_owned()
                    } else {
                        "0".to_owned()
                    };
                    for (lo, hi) in set.runs() {
                        use std::fmt::Write;
                        write!(encoded, ";{lo},{hi}").expect("string write");
                    }
                    let text = c.constant(at, Value::String(encoded.into()))?;
                    c.apply(at, Op::CharsIn, vec![reg, text])?
                }
                TextRule::CharsExpr(_) => {
                    unreachable!("character domains are resolved before lowering")
                }
                TextRule::Pattern(_) => unreachable!(),
                TextRule::Unique(_) | TextRule::Sorted(_) => {
                    unreachable!("array rule in string domain")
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

    fn pattern_membership(
        c: &mut Checker<'_>,
        at: Span,
        value: Candidate<'_>,
        pattern: &crate::Pattern,
        prior: Option<Reg>,
    ) -> Result<Reg> {
        let prior_truth = prior
            .map(|id| matches!(c.fact(id), Value::Bool(true)))
            .unwrap_or(true);
        let branch = prior.map(|old| {
            c.mark(
                at,
                Inst::Branch(
                    old,
                    Edge {
                        target: 0,
                        args: vec![],
                    },
                    Edge {
                        target: 0,
                        args: vec![],
                    },
                ),
            )
        });
        let rhs = branch.map(|_| c.mark(at, Inst::Block));
        let source = c.constant(at, Value::String(pattern.source.clone()))?;
        let args = vec![value.id, source];
        let evaluate = !c.skipped && value.knowledge == Knowledge::Constant && prior_truth;
        let matches = if evaluate {
            let Value::String(s) = c.fact(value.id).clone() else {
                unreachable!()
            };
            c.budget.match_pattern(pattern, &s, at)?
        } else {
            false
        };
        let test = c.push(
            at,
            Inst::Apply(Op::PatternMatches, args),
            Some(Value::Bool(matches)),
        )?;
        let Some(old) = prior else { return Ok(test) };
        let joined_fact = if prior_truth {
            c.fact(test).clone()
        } else {
            Value::Bool(false)
        };
        let join = c.program.0.len() + 1;
        c.mark(
            at,
            Inst::Jump(Edge {
                target: join,
                args: vec![test],
            }),
        );
        c.mark(at, Inst::Block);
        c.program.0[branch.unwrap()].inst = Inst::Branch(
            old,
            Edge {
                target: rhs.unwrap(),
                args: vec![],
            },
            Edge {
                target: join,
                args: vec![old],
            },
        );
        c.push(at, Inst::Param, Some(joined_fact))
    }
}
