use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn edge(target: usize) -> Edge {
    Edge {
        target,
        args: vec![],
    }
}

impl<'a> Checker<'a> {
    fn mark(&mut self, span: Span, inst: Inst) -> Reg {
        let id = self.program.0.len();
        self.program.0.push(Step {
            span,
            ty: None,
            inst,
        });
        self.facts.push(None);
        id
    }

    fn parameter(&mut self, span: Span, mut value: Candidate<'a>) -> Option<Candidate<'a>> {
        let fact = self.fact(value.id).clone();
        value.id = match self.push(span, Inst::Param, Some(fact)) {
            Ok(id) => id,
            Err(error) => {
                self.errors.push(error);
                return None;
            }
        };
        Some(value)
    }

    fn boolean(&mut self, value: Candidate<'a>, span: Span, condition: bool) -> Option<bool> {
        if let Value::Bool(b) = self.fact(value.id) {
            return Some(*b);
        }
        self.errors.push(if condition {
            span.error("WrongType", "if condition must be Boolean")
        } else {
            span.error("InvalidOperation", "logical operands must be Boolean")
        });
        None
    }

    pub(super) fn logic(
        &mut self,
        and: bool,
        operators: &[Span],
        terms: &[Expr<'a>],
    ) -> Option<Candidate<'a>> {
        if self.names_only {
            self.operands(terms);
            return None;
        }
        let mut left = self.expr(&terms[0]);
        for (&at, term) in operators.iter().zip(&terms[1..]) {
            if self.exhausted.is_some() {
                return None;
            }
            let take = left
                .and_then(|v| self.boolean(v, at, false))
                .map(|b| b == and);
            let branch = left.map(|v| self.mark(at, Inst::Branch(v.id, edge(0), edge(0))));
            let rhs = self.mark(at, Inst::Block);
            let skipped = self.skipped;
            self.skipped |= take != Some(true);
            let right = self.expr(term);
            self.skipped = skipped;
            let valid = right.and_then(|v| self.boolean(v, at, false));
            let (Some(a), Some(b), Some(branch), Some(take), Some(_)) =
                (left, right, branch, take, valid)
            else {
                left = None;
                continue;
            };
            if a.name.is_some() && b.name.is_some() && a.name != b.name {
                self.errors.push(at.error(
                    "WrongType",
                    "logical operands have incompatible nominal types",
                ));
                left = None;
                continue;
            }
            let join = self.program.0.len() + 1;
            self.mark(
                at,
                Inst::Jump(Edge {
                    target: join,
                    args: vec![b.id],
                }),
            );
            self.mark(at, Inst::Block);
            let short = Edge {
                target: join,
                args: vec![a.id],
            };
            let (yes, no) = if and {
                (edge(rhs), short)
            } else {
                (short, edge(rhs))
            };
            self.program.0[branch].inst = Inst::Branch(a.id, yes, no);
            let name = a.name.or(b.name);
            left = self.parameter(
                at,
                Candidate {
                    id: if take { b.id } else { a.id },
                    name,
                    pending: name.is_some(),
                    flow: a.flow || b.flow,
                },
            );
        }
        left
    }

    pub(super) fn conditional(&mut self, span: Span, arms: Vec<Arm<'a>>) {
        if self.names_only {
            for arm in arms {
                if let Some(test) = arm.condition {
                    self.expr(&test);
                }
                self.block(None, arm.body);
            }
            return;
        }
        // All inputs in the executable scalar subset have exact payloads.
        // Select one fact environment, but emit and type-check every arm.
        // A false edge leads to the next test, not to the next body.
        let outer = std::mem::take(&mut self.locals);
        let slots = outer.0.iter().map(HashMap::len).sum::<usize>();
        let parent_skipped = self.skipped;
        let mut selected = None;
        let mut exits = vec![];
        let mut changed = BTreeSet::new();
        let mut needs_default = true;
        for arm in arms {
            if self.exhausted.is_some() || slots > self.scope_budget {
                self.exhausted.get_or_insert(span);
                break;
            }
            self.scope_budget -= slots;
            self.locals = outer.clone();
            self.skipped = parent_skipped || selected.is_some();
            let mut branch = None;
            let mut take = true;
            let at = if let Some(test) = arm.condition {
                let v = self.expr(&test);
                let Some((v, b)) = v.and_then(|v| self.boolean(v, test.span, true).map(|b| (v, b)))
                else {
                    self.skipped = true;
                    self.block(None, arm.body);
                    continue;
                };
                take = b;
                let yes = self.program.0.len() + 1;
                branch = Some(self.mark(test.span, Inst::Branch(v.id, edge(yes), edge(0))));
                self.mark(test.span, Inst::Block);
                test.span
            } else {
                needs_default = false;
                span
            };
            if take && selected.is_none() {
                selected = Some(exits.len());
            }
            self.skipped |= !take;
            self.block(None, arm.body);
            let mut writes = BTreeMap::new();
            for (depth, frame) in self.locals.0.iter().enumerate() {
                for (&name, local) in frame {
                    let old = outer.0[depth][name].value;
                    if local.value.map(|v| v.id) != old.map(|v| v.id) {
                        changed.insert((depth, name));
                        writes.insert((depth, name), local.value);
                    }
                }
            }
            exits.push((self.mark(at, Inst::Jump(edge(0))), writes));
            if let Some(id) = branch {
                let next = self.mark(at, Inst::Block);
                if let Inst::Branch(_, _, no) = &mut self.program.0[id].inst {
                    no.target = next;
                }
            }
        }
        self.locals = outer;
        self.skipped = parent_skipped;
        if self.exhausted.is_some() {
            return;
        }
        if needs_default {
            exits.push((self.mark(span, Inst::Jump(edge(0))), BTreeMap::new()));
        }
        let join = self.mark(span, Inst::Block);
        for &(id, _) in &exits {
            if let Inst::Jump(e) = &mut self.program.0[id].inst {
                e.target = join;
            }
        }
        for key @ (depth, name) in changed {
            let old = self.locals.0[depth][name].value;
            let mut chosen = old;
            for (index, (id, writes)) in exits.iter().enumerate() {
                let v = writes.get(&key).copied().unwrap_or(old);
                if Some(index) == selected {
                    chosen = v;
                }
                if let (Some(v), Inst::Jump(e)) = (v, &mut self.program.0[*id].inst) {
                    e.args.push(v.id);
                }
            }
            let value = chosen.and_then(|v| self.parameter(span, v));
            self.locals.0[depth].get_mut(name).unwrap().value = value;
        }
    }
}
