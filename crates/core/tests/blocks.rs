use kakoi_core::{Span, ir::*};

fn step(inst: Inst, ty: Option<Type>) -> Step {
    Step {
        span: Span(0, 1),
        inst,
        ty,
    }
}
fn unit(inst: Inst) -> Step {
    step(inst, None)
}
fn int(n: i32) -> Step {
    step(Inst::Const(Value::Int(n.into())), Some(Type::Int))
}
fn flag(b: bool) -> Step {
    step(Inst::Const(Value::Bool(b)), Some(Type::Bool))
}
fn edge(target: usize, args: &[Reg]) -> Edge {
    Edge {
        target,
        args: args.to_vec(),
    }
}
fn param() -> Step {
    step(Inst::Param, Some(Type::Int))
}
fn diamond(b: bool) -> Program {
    use Inst::*;
    Program(vec![
        unit(Block),
        flag(b),
        unit(Branch(1, edge(3, &[]), edge(6, &[]))),
        unit(Block),
        int(7),
        unit(Jump(edge(9, &[4]))),
        unit(Block),
        int(11),
        unit(Jump(edge(9, &[7]))),
        unit(Block),
        param(),
        unit(Print(vec![10])),
        unit(Exit),
    ])
}
#[test]
fn joins_and_source_ranges() {
    for (b, expected) in [(true, "7\n"), (false, "11\n")] {
        let mut ir = diamond(b);
        ir.verify_source("a").unwrap();
        let mut out = vec![];
        ir.interpret(&mut out).unwrap();
        assert_eq!(out, expected.as_bytes());
        for step in &mut ir.0 {
            step.span = Span(0, 3);
        }
        ir.verify_source("海").unwrap();
        for i in [0, 2, 5, 10, 12] {
            ir.0[i].span = Span(0, 1);
            assert!(ir.verify_source("海").is_err());
            ir.0[i].span = Span(0, 3);
            ir.verify_source("海").unwrap();
        }
    }
}

#[test]
fn reject_malformed_blocks_and_non_dominating_uses() {
    use Inst::*;
    let mut bad = vec![];
    for (i, replacement) in [
        (0, unit(Exit)),
        (1, param()),
        (2, unit(Branch(1, edge(3, &[]), edge(usize::MAX, &[])))),
        (1, int(0)),
        (2, unit(Branch(1, edge(3, &[]), edge(3, &[])))),
        (5, unit(Jump(edge(0, &[])))),
        (5, unit(Jump(edge(10, &[4])))),
        (5, unit(Jump(edge(9, &[])))),
        (8, unit(Jump(edge(9, &[7, 7])))),
        (8, unit(Jump(edge(9, &[4])))),
        (8, unit(Jump(edge(9, &[8])))),
        (7, flag(false)),
        (10, unit(Param)),
        (11, param()),
        (11, unit(Print(vec![4]))),
        (11, unit(Print(vec![usize::MAX]))),
        (8, unit(Print(vec![7]))),
        (10, unit(Exit)),
        (12, step(Exit, Some(Type::Int))),
        (12, unit(Block)),
        (12, unit(Jump(edge(9, &[10])))),
    ] {
        let mut ir = diamond(true);
        ir.0[i] = replacement;
        bad.push(ir);
    }
    let mut no_end = diamond(false);
    no_end.0.pop();
    bad.push(no_end);
    let mut trailing = diamond(false);
    trailing.0.push(int(0));
    bad.push(trailing);
    for ir in bad {
        assert!(ir.verify().is_err(), "{ir}");
        let mut out = vec![];
        assert_eq!(
            ir.interpret(&mut out).unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
        assert!(out.is_empty());
    }
}

#[test]
fn flat_dump_and_out_of_order_spans_are_unchanged() {
    let mut p = Program(vec![int(7), unit(Inst::Print(vec![0]))]);
    p.0[1].span = Span(5, 6);
    assert_eq!(
        p.to_string(),
        "%0: Int = const Int(7)  ; bytes 0..1\nprint %0  ; bytes 5..6\n"
    );
    p.verify_source("abcdef").unwrap();
    let mut graph = diamond(true);
    for step in &mut graph.0 {
        step.span = Span(50, 53);
    }
    graph.0[2].span = Span(2, 4);
    graph.verify().unwrap();
    assert!(
        graph
            .to_string()
            .contains("branch %1, bb3(), bb6()  ; bytes 2..4")
    );
}

#[test]
fn large_chains_verify_without_recursive_graph_traversal() {
    let mut ir = Program::default();
    for i in 0..10000 {
        ir.0.push(unit(Inst::Block));
        ir.0.push(unit(Inst::Jump(edge(2 * i + 2, &[]))));
    }
    ir.0.extend([unit(Inst::Block), unit(Inst::Exit)]);
    ir.interpret(std::io::sink()).unwrap();
}
