//! Lower control flow from source-order registers to block-local KIR.
//! The checker supplies explicit parameters for alternative definitions at a
//! join. An earlier definition may also be needed unchanged (e.g. a previous
//! print argument). Reverse passes find those live-ins, including through
//! intermediate blocks that never read them. No global registers escape.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const MAX_TRANSFERS: usize = 1_048_576;

pub(super) fn finish(ir: Program) -> Result<Program> {
    finish_with(ir, false)
}

pub(super) fn finish_function(ir: Program) -> Result<Program> {
    finish_with(ir, true)
}

fn finish_with(mut ir: Program, function: bool) -> Result<Program> {
    let Some(span) =
        ir.0.iter()
            .find(|s| matches!(s.inst, Inst::Jump(..) | Inst::Branch(..)))
            .map(|s| s.span)
    else {
        if !function {
            return Ok(ir);
        }
        let at = ir.0.first().map_or(Span(0, 1), |step| step.span);
        for step in &mut ir.0 {
            match &mut step.inst {
                Inst::Apply(_, args)
                | Inst::Print(args)
                | Inst::Call { args, .. }
                | Inst::Array { elements: args, .. }
                | Inst::Record { fields: args, .. } => {
                    for reg in args {
                        *reg += 1;
                    }
                }
                Inst::Field { record, .. } => *record += 1,
                Inst::Return(Some(reg)) => *reg += 1,
                Inst::Jump(edge) => {
                    edge.target += 1;
                    for reg in &mut edge.args {
                        *reg += 1;
                    }
                }
                _ => {}
            }
        }
        ir.0.insert(
            0,
            Step {
                span: at,
                ty: None,
                inst: Inst::Block,
            },
        );
        return Ok(ir);
    };
    if !function {
        ir.0.push(Step {
            span,
            ty: None,
            inst: Inst::Exit,
        });
    }
    let mut inputs: BTreeMap<usize, BTreeSet<Reg>> = BTreeMap::new();
    let mut needed = BTreeSet::new();
    let mut budget = MAX_TRANSFERS;
    // Forward targets are available immediately. Back edges also need the
    // unchanged live-ins of their header (including enclosing loop binders).
    // Iterate to a fixed point. Charge repeated work against the same limit.
    let mut headers = BTreeSet::new();
    loop {
        let mut changed = false;
        for (id, step) in ir.0.iter().enumerate().rev() {
            needed.remove(&id);
            let mut transfer = |edge: &Edge| -> Result<()> {
                if edge.target < id {
                    headers.insert(edge.target);
                }
                let pass = inputs.get(&edge.target).into_iter().flatten();
                budget = budget
                    .checked_sub(
                        1 + inputs.get(&edge.target).map_or(0, BTreeSet::len) + edge.args.len(),
                    )
                    .ok_or_else(|| step.span.limit())?;
                needed.extend(pass);
                needed.extend(&edge.args);
                Ok(())
            };
            match &step.inst {
                Inst::Block => {
                    if headers.contains(&id) && inputs.get(&id) != Some(&needed) {
                        changed = true;
                    }
                    inputs.insert(id, std::mem::take(&mut needed));
                }
                Inst::Jump(edge) => transfer(edge)?,
                Inst::Branch(cond, yes, no) => {
                    transfer(yes)?;
                    transfer(no)?;
                    needed.insert(*cond);
                }
                Inst::Apply(_, args)
                | Inst::Print(args)
                | Inst::Call { args, .. }
                | Inst::Array { elements: args, .. }
                | Inst::Record { fields: args, .. } => needed.extend(args),
                Inst::Field { record, .. } => {
                    needed.insert(*record);
                }
                Inst::Return(Some(reg)) => {
                    needed.insert(*reg);
                }
                _ => {}
            }
        }
        debug_assert!(needed.is_empty());
        if !changed {
            break;
        }
    }

    // Add the implicit entry marker and reserve space for live-ins before
    // the explicit parameters. Sorted register order keeps dumps stable.
    let mut extra = 1;
    let mut labels = BTreeMap::new();
    for (&id, args) in &inputs {
        labels.insert(id, id + extra);
        extra += args.len();
    }
    let mut out = Vec::with_capacity(ir.0.len() + extra);
    out.push(Step {
        span,
        ty: None,
        inst: Inst::Block,
    });
    let mut regs = vec![0; ir.0.len()];
    for (id, mut step) in ir.0.into_iter().enumerate() {
        if matches!(step.inst, Inst::Block) {
            out.push(step);
            for &reg in &inputs[&id] {
                let def = &out[regs[reg]];
                regs[reg] = out.len();
                out.push(Step {
                    span: def.span,
                    ty: def.ty,
                    inst: Inst::Param,
                });
            }
            continue;
        }
        let remap = |edge: &mut Edge| {
            edge.args = inputs[&edge.target]
                .iter()
                .chain(&edge.args)
                .map(|&i| regs[i])
                .collect();
            edge.target = labels[&edge.target];
        };
        match &mut step.inst {
            Inst::Jump(edge) => remap(edge),
            Inst::Branch(cond, yes, no) => {
                *cond = regs[*cond];
                remap(yes);
                remap(no);
            }
            Inst::Apply(_, args)
            | Inst::Print(args)
            | Inst::Call { args, .. }
            | Inst::Array { elements: args, .. }
            | Inst::Record { fields: args, .. } => {
                for i in args {
                    *i = regs[*i];
                }
            }
            Inst::Field { record, .. } => *record = regs[*record],
            Inst::Return(Some(reg)) => *reg = regs[*reg],
            _ => {}
        }
        regs[id] = out.len();
        out.push(step);
    }
    Ok(Program(out))
}
