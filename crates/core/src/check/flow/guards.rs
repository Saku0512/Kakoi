//! Split feasible outcomes without joining the other live bindings.
//! Only a direct read can narrow the stored value. A second draw and the
//! inverse of a computed expression never receive a guard witness.
use super::*;

fn binding<'a>(e: &Expr<'a>) -> Option<&'a str> {
    match e.node {
        Node::Read(name) => Some(name.0),
        _ => None,
    }
}

#[derive(Default)]
struct Test<'a> {
    yes: bool,
    no: bool,
    update: Option<(&'a str, Option<Fact>, Option<Fact>)>,
}

impl<'a> Test<'a> {
    fn known(value: bool) -> Self {
        Self {
            yes: value,
            no: !value,
            update: None,
        }
    }
    fn restrict(key: Option<&'a str>, input: &IntegerSet, target: &IntegerSet) -> Self {
        let yes = input.intersection(target);
        let no = input.difference(target);
        Self {
            yes: yes.minimum().is_some(),
            no: no.minimum().is_some(),
            update: key.map(|k| {
                (
                    k,
                    Some(Fact::Int(Rc::new(yes))),
                    Some(Fact::Int(Rc::new(no))),
                )
            }),
        }
    }
    fn boolean(key: Option<&'a str>, when_true: bool, when_false: bool) -> Self {
        Self {
            yes: when_true || when_false,
            no: !when_true || !when_false,
            update: key.map(|k| {
                (
                    k,
                    Fact::truth(when_true, when_false),
                    Fact::truth(!when_true, !when_false),
                )
            }),
        }
    }
}

impl<'a> Flow<'_, 'a> {
    // When logic is used as a value, collect the possible truth values
    // for each input without writing temporary refinements to the caller.
    pub(super) fn boolean_values(&mut self, e: &Expr<'a>, paths: &[Path<'a>]) -> Result<Values> {
        self.cost(e.span, paths.iter().map(Path::cost).sum())?;
        let mut inputs = paths.to_vec();
        for (index, p) in inputs.iter_mut().enumerate() {
            p.origin = index;
        }
        let (yes, no) = self.split(e, inputs)?;
        let mut result = vec![(false, false); paths.len()];
        for p in yes {
            result[p.origin].0 = true;
        }
        for p in no {
            result[p.origin].1 = true;
        }
        if result.iter().any(|&(y, n)| y || n) {
            for (path, &(yes, no)) in paths.iter().zip(&result) {
                if !yes && !no {
                    path.stopped.set(true);
                }
            }
        }
        Ok(result.into_iter().map(|(y, n)| Fact::truth(y, n)).collect())
    }

    pub(super) fn split(
        &mut self,
        e: &Expr<'a>,
        mut paths: Paths<'a>,
    ) -> Result<(Paths<'a>, Paths<'a>)> {
        self.cost(e.span, paths.len())?;
        let tests: Vec<Test> = match &e.node {
            Node::Logic {
                and,
                terms,
                operators,
            } => {
                let mut done = vec![];
                for term in terms {
                    if paths.is_empty() {
                        break;
                    }
                    let (yes, no) = self.split(term, paths)?;
                    if *and {
                        done.extend(no);
                        paths = yes;
                    } else {
                        done.extend(yes);
                        paths = no;
                    }
                    if done.len() + paths.len() > MAX_PATHS {
                        return Err(e.span.limit());
                    }
                }
                if operators.iter().any(|op| self.invalid.contains(op)) {
                    return Ok((vec![], vec![]));
                }
                return Ok(if *and { (paths, done) } else { (done, paths) });
            }
            Node::Apply(Op::Not, _, args) => {
                let (yes, no) = self.split(&args[0], paths)?;
                return Ok((no, yes));
            }
            Node::Membership(at, lhs, ty) => {
                let values = self.expr(lhs, &paths)?;
                let Some(domain) = self.c.domain(ty) else {
                    return Ok((vec![], vec![]));
                };
                values
                    .into_iter()
                    .map(|fact| {
                        Ok(match fact {
                            Some(Fact::Int(set)) if domain.ty == Type::Int => {
                                if let Some(target) = &domain.bounds {
                                    self.cost(*at, set.cost() + target.cost())?;
                                    Test::restrict(binding(lhs), &set, target)
                                } else {
                                    Test::known(true)
                                }
                            }
                            Some(Fact::Exact(Value::Char(c))) if domain.ty == Type::Char => {
                                Test::known(
                                    domain
                                        .bounds
                                        .as_ref()
                                        .is_none_or(|s| s.contains(&scalar_rank(c))),
                                )
                            }
                            Some(Fact::Exact(Value::String(s))) if domain.ty == Type::String => {
                                match domain.text.check(
                                    &s,
                                    domain.name,
                                    "in",
                                    *at,
                                    &mut self.c.budget,
                                ) {
                                    Err(e) if e.code == "ResourceLimit" => return Err(e),
                                    result => Test::known(result.is_ok()),
                                }
                            }
                            Some(Fact::Exact(Value::Bool(_)) | Fact::Either)
                                if domain.ty == Type::Bool =>
                            {
                                Test::known(true)
                            }
                            _ => Test::default(),
                        })
                    })
                    .collect::<Result<_>>()?
            }
            Node::Apply(op, at, args)
                if matches!(op, Op::Eq | Op::Ne | Op::Gt | Op::Ge | Op::Lt | Op::Le) =>
            {
                let left = self.expr(&args[0], &paths)?;
                let right = self.expr(&args[1], &paths)?;
                // Even equal base types cannot justify a branch when the
                // nominal comparison itself failed structural checking.
                if self.invalid.contains(at) {
                    return Ok((vec![], vec![]));
                }
                left.into_iter()
                    .zip(right)
                    .map(|(l, r)| {
                        let compare = |a: &Value, b: &Value| match op.eval(&[a, b]) {
                            Ok(Value::Bool(v)) => v,
                            _ => false,
                        };
                        Ok(match (l, r) {
                            (Some(Fact::Int(a)), Some(Fact::Int(b))) => {
                                self.cost(*at, a.cost() + b.cost())?;
                                let (yes, no) = numbers::comparison(*op, &a, &b);
                                if yes && no {
                                    for (i, x, y) in [(0, &a, &b), (1, &b, &a)] {
                                        if let Some(key) = binding(&args[i]) {
                                            let k = y.minimum().unwrap();
                                            if y.maximum().as_ref() == Some(k) {
                                                let range = numbers::restriction(x, *op, k, i == 1);
                                                return Ok(Test::restrict(Some(key), x, &range));
                                            }
                                        }
                                    }
                                }
                                Test {
                                    yes,
                                    no,
                                    update: None,
                                }
                            }
                            (Some(Fact::Exact(a)), Some(Fact::Exact(b))) if a.ty() == b.ty() => {
                                Test::known(compare(&a, &b))
                            }
                            (Some(Fact::Either), Some(Fact::Either)) => {
                                Test::boolean(None, true, false)
                            }
                            (Some(Fact::Either), Some(Fact::Exact(b @ Value::Bool(_)))) => {
                                Test::boolean(
                                    binding(&args[0]),
                                    compare(&Value::Bool(true), &b),
                                    compare(&Value::Bool(false), &b),
                                )
                            }
                            (Some(Fact::Exact(a @ Value::Bool(_))), Some(Fact::Either)) => {
                                Test::boolean(
                                    binding(&args[1]),
                                    compare(&a, &Value::Bool(true)),
                                    compare(&a, &Value::Bool(false)),
                                )
                            }
                            _ => Test::default(),
                        })
                    })
                    .collect::<Result<_>>()?
            }
            _ => self
                .expr(e, &paths)?
                .into_iter()
                .map(|fact| match fact {
                    Some(Fact::Exact(Value::Bool(b))) => Test::known(b),
                    Some(Fact::Either) => Test::boolean(binding(e), true, false),
                    _ => Test::default(),
                })
                .collect(),
        };
        let (mut yes, mut no) = (vec![], vec![]);
        for (mut path, test) in paths.into_iter().zip(tests) {
            if test.yes && test.no {
                self.cost(e.span, path.cost())?;
                let mut other = path.clone();
                if let Some((key, a, b)) = test.update {
                    path.assign(key, a);
                    other.assign(key, b);
                }
                yes.push(path);
                no.push(other);
            } else if test.yes {
                yes.push(path);
            } else if test.no {
                no.push(path);
            }
        }
        Ok((yes, no))
    }
}
