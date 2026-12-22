//! Check each reachable rank with exact incoming facts, but keep just one
//! copy of the body in KIR. The cursor walks normalized runs at runtime.
use super::*;

fn edge(target: Reg, args: Vec<Reg>) -> Edge {
    Edge { target, args }
}

fn binder<'a>(name: Name<'a>, domain: Option<Domain<'a>>, id: Option<Reg>) -> Local<'a> {
    Local {
        span: name.1,
        mutable: Some(false),
        value: id.map(|id| Candidate {
            id,
            name: domain.as_ref().and_then(|d| d.name),
            knowledge: Knowledge::Flow,
            pending: false,
        }),
        domain,
    }
}

// No assignments, calls producing values, pending corrections or arithmetic.
// Each reachable rank has the same typing obligations and no outgoing writes.
// Print effects still execute once per rank in both engines.
fn output_only(body: &[Stmt]) -> bool {
    body.iter().all(|s| {
        matches!(s, Stmt::Call(Name("print", _), args)
        if args.iter().all(|a| matches!(a.node, Node::Read(_) | Node::Lit(_))))
    })
}

impl<'a> Checker<'a> {
    pub(super) fn loop_step(&mut self) -> bool {
        if let Some(at) = self.loop_site {
            if self.loop_work == 0 {
                self.budget.exhausted.get_or_insert(at);
                return false;
            }
            self.loop_work -= 1;
        }
        true
    }

    fn rewind(&mut self, pos: usize) {
        self.program.0.truncate(pos);
        self.facts.truncate(pos);
    }

    pub(super) fn integer_loop(
        &mut self,
        at: Span,
        name: Name<'a>,
        ty: Option<&TypeExpr<'a>>,
        body: &[Stmt<'a>],
    ) -> Result<()> {
        // A one-sided restriction on plain int is already known to be
        // infinite, even though open ranges are not executable in general.
        let d = match ty.map(|t| t.0.as_slice()) {
            Some(
                [
                    TypePart::Atom(
                        Name("int", _),
                        Some(Constraint::Extended {
                            base: Type::Int,
                            unbounded: true,
                            ..
                        }),
                    ),
                ],
            ) => resolve(&self.types, Name("int", at))?,
            _ => ty.and_then(|t| self.domain(t)),
        };
        let mut empty = false;
        if let Some(domain) = &d {
            if domain.ty != Type::Int {
                self.unsupported(at, "non-integer iteration");
            } else if let Some(set) = domain.bounds.as_deref().filter(|s| !s.inverted()) {
                self.budget.charge_domain(set.cost(), at)?;
                if set.minimum().is_some() {
                    let site = self.loop_site.replace(at);
                    let result = self.finite_loop(at, name, domain, set, body);
                    self.loop_site = site;
                    return result;
                }
                empty = true;
            } else {
                self.errors.push(at.error(
                    "InvalidDomain",
                    "iteration requires a finite integer domain",
                ));
            }
        }

        // Even an empty domain requires structural and closed checks. The
        // typed placeholder cannot justify a flow-dependent diagnostic.
        let pos = self.facts.len();
        let mut outer = std::mem::take(&mut self.locals);
        let skipped = self.skipped;
        if self.fork(at, &outer) {
            self.skipped = true;
            let id = if empty {
                Some(self.constant(at, Value::Int(BigInt::ZERO))?)
            } else {
                None
            };
            self.block(Some((name, binder(name, d, id))), body);
            if !empty {
                // When enumeration is unresolved, a possible write must
                // not leave the entry payload available after the loop.
                for (depth, frame) in outer.0.iter_mut().enumerate() {
                    for (&key, old) in frame {
                        if self.locals.0[depth][key].value != old.value {
                            old.forget_payload();
                        }
                    }
                }
            }
        }
        self.locals = outer;
        self.skipped = skipped;
        self.rewind(pos);
        Ok(())
    }

    fn finite_loop(
        &mut self,
        at: Span,
        name: Name<'a>,
        d: &Domain<'a>,
        set: &IntegerSet,
        body: &[Stmt<'a>],
    ) -> Result<()> {
        let mut slots = vec![];
        let mut incomplete = false;
        self.budget
            .charge_domain(self.locals.0.iter().map(HashMap::len).sum(), at)?;
        for (depth, frame) in self.locals.0.iter().enumerate() {
            for (&key, local) in frame {
                if local.mutable == Some(true) && local.value.is_none() {
                    // An earlier failure left this slot without an input
                    // register. A later assignment cannot be replayed safely.
                    incomplete = true;
                } else if local.mutable == Some(true) {
                    slots.push((depth, key));
                }
            }
        }
        slots.sort_unstable();
        let carried = |scope: &Scopes<'a>| {
            slots
                .iter()
                .map(|&(depth, key)| scope.0[depth][key].value)
                .collect::<Option<Vec<_>>>()
        };
        let first = set.minimum().unwrap().clone();
        let maximum = set.maximum().unwrap();
        let start = self.constant(at, Value::Int(first.clone()))?;
        let header = self.facts.len() + 1;
        let mut args = vec![start];
        args.extend(carried(&self.locals).unwrap().iter().map(|v| v.id));
        self.mark(at, Inst::Jump(edge(header, args)));
        self.mark(at, Inst::Block);
        let cursor = self.push(name.1, Inst::Param, Some(Value::Int(first)))?;
        let mut params = vec![];
        for &(depth, key) in &slots {
            let v = self.locals.0[depth][key].value.unwrap();
            let id = self.push(at, Inst::Param, Some(self.fact(v.id).clone()))?;
            self.locals.0[depth]
                .get_mut(key)
                .unwrap()
                .value
                .as_mut()
                .unwrap()
                .id = id;
            params.push(id);
        }
        let pos = self.facts.len();
        let summarize = self.skipped || output_only(body);
        let before = self.errors.len();
        'runs: for (lo, hi) in set.runs() {
            let mut n = lo.clone();
            loop {
                if !summarize {
                    if self.ranks == 0 {
                        self.budget.exhausted.get_or_insert(at);
                        return Err(at.limit());
                    }
                    self.ranks -= 1;
                }
                self.budget.charge_domain(1 + slots.len(), at)?;
                self.facts[cursor] = Some(Value::Int(n.clone()));
                self.block(
                    Some((name, binder(name, Some(d.clone()), Some(cursor)))),
                    body,
                );
                let outputs = carried(&self.locals);
                if self.budget.exhausted.is_some()
                    || self.errors.len() != before
                    || incomplete
                    || outputs.is_none()
                {
                    // Do not expose an intermediate rank as the final state
                    // during recovery. Keep declared types for later checks.
                    for frame in &mut self.locals.0 {
                        for slot in frame.values_mut().filter(|s| s.mutable == Some(true)) {
                            slot.forget_payload();
                        }
                    }
                    return Ok(());
                }
                if summarize || n == maximum {
                    break 'runs;
                }
                // Stage simultaneously, including swaps and repeated arguments.
                // Rebuild the same instructions with the next rank's facts.
                let facts = outputs
                    .unwrap()
                    .iter()
                    .map(|v| self.fact(v.id).clone())
                    .collect::<Vec<_>>();
                self.rewind(pos);
                for ((&(depth, key), &id), fact) in slots.iter().zip(&params).zip(facts) {
                    self.facts[id] = Some(fact);
                    self.locals.0[depth]
                        .get_mut(key)
                        .unwrap()
                        .value
                        .as_mut()
                        .unwrap()
                        .id = id;
                }
                if n == hi {
                    break;
                }
                n += 1u8;
            }
        }
        let Some(values) = carried(&self.locals) else {
            return Ok(());
        };
        self.latch(at, header, cursor, set, &values)
    }

    fn latch(
        &mut self,
        at: Span,
        header: Reg,
        cursor: Reg,
        set: &IntegerSet,
        values: &[Candidate<'a>],
    ) -> Result<()> {
        // Exit directly after the last rank. At a gap jump straight to the
        // following run, regardless of the number of absent integers.
        let back = |next| {
            edge(
                header,
                std::iter::once(next)
                    .chain(values.iter().map(|v| v.id))
                    .collect(),
            )
        };
        let last = self.constant(at, Value::Int(set.maximum().unwrap()))?;
        let done = self.apply(at, Op::Eq, vec![cursor, last])?;
        let end = self.mark(at, Inst::Branch(done, edge(0, vec![]), edge(0, vec![])));
        let advance = self.mark(at, Inst::Block);
        for ((_, hi), (lo, _)) in set.runs().zip(set.runs().skip(1)) {
            self.budget.charge_domain(1 + values.len(), at)?;
            let boundary = self.constant(at, Value::Int(hi))?;
            let test = self.apply(at, Op::Eq, vec![cursor, boundary])?;
            let next = self.constant(at, Value::Int(lo.clone()))?;
            let fallthrough = self.facts.len() + 1;
            self.mark(
                at,
                Inst::Branch(test, back(next), edge(fallthrough, vec![])),
            );
            self.mark(at, Inst::Block);
        }
        let one = self.constant(at, Value::Int(1.into()))?;
        let next = self.apply(at, Op::Add, vec![cursor, one])?;
        self.mark(at, Inst::Jump(back(next)));
        let exit = self.mark(at, Inst::Block);
        self.program.0[end].inst = Inst::Branch(done, edge(exit, vec![]), edge(advance, vec![]));
        Ok(())
    }
}
