use kakoi_core::{
    BigInt, Span, check,
    integer_set::IntegerSet,
    ir::{Inst, Program, Step, Type},
    sampling::{Choices, Population},
};
use std::sync::Arc;

fn execute(body: &str, ranks: &[i64]) -> (Vec<u8>, Option<String>) {
    let source = format!("type Die=int[1..6];type Flag=bool;fn main(){{{body}}}");
    let ir = check(source.as_bytes()).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    let mut out = vec![];
    let mut choices = Choices::from_ranks(ranks.iter().copied().map(BigInt::from));
    let error = ir
        .interpret_with(&mut out, &mut choices)
        .err()
        .map(|e| e.to_string());
    (out, error)
}

#[test]
fn draw_is_a_typed_effect_even_when_its_result_is_dead() {
    let src = "fn main(){print('海');let unused=?int[1];let x=?bool;print(x,x);}";
    let ir = check(src.as_bytes()).unwrap();
    let sites: Vec<_> =
        ir.0.iter()
            .filter(|s| matches!(s.inst, Inst::Draw(_)))
            .map(|s| (s.ty, &src[s.span.0..s.span.1]))
            .collect();
    assert_eq!(sites, [(Some(Type::Int), "?"), (Some(Type::Bool), "?")]);
    let mut choices = Choices::from_ranks([0.into(), 1.into()]);
    let mut out = vec![];
    ir.interpret_with(&mut out, &mut choices).unwrap();
    assert_eq!(out, "海\ntrue true\n".as_bytes());
    let err = ir.interpret_with(&mut out, &mut choices).unwrap_err();
    assert_eq!(err.to_string(), "ChoiceExhausted");
    assert_eq!(out, "海\ntrue true\n海\n".as_bytes());
}

#[test]
fn draws_across_joins_correct_at_writes_and_preserve_effect_order() {
    let body = "var x=0;if(?Flag){x=base(?Die);}else if(?bool){x=7;}else{x=9;}print(x,?int[1..3]);";
    for (ranks, expected) in [
        (&[1, 3, 1][..], "4 2\n"),
        (&[0, 1, 0], "7 1\n"),
        (&[0, 0, 2], "9 3\n"),
    ] {
        assert_eq!(execute(body, ranks), (expected.as_bytes().to_vec(), None));
    }
    let src=b"type T=int[1..3]=>wrap;fn main(){var n:T=?int[-1..4];for(i in int[1..2]){if(?bool){n+=?int[1..3];}print(n);}print(T(?int[0]));}";
    let ir = check(src).unwrap();
    let mut out = vec![];
    ir.interpret_with(
        &mut out,
        &mut Choices::from_ranks([5, 1, 1, 0, 0].map(BigInt::from)),
    )
    .unwrap();
    assert_eq!(out, b"3\n3\n3\n");
}

#[test]
fn no_choices_on_skipped_paths_or_pure_inputs() {
    assert_eq!(
        execute(
            "for(i in int[2..1]){print(?bool);}if(false){print(?Die);}print(false&&?bool,true||?bool);",
            &[]
        ),
        (b"false true\n".to_vec(), None)
    );
    assert_eq!(
        execute("print(0);print(?bool,?bool);", &[0]),
        (b"0\n".to_vec(), Some("ChoiceExhausted".into()))
    );
    assert_eq!(
        execute("print(1/?int[0..1],?Die);", &[0]),
        (vec![], Some("ZeroDivisor".into()))
    );
    for rank in [-1, 6] {
        assert_eq!(
            execute("print(?Die);", &[rank]),
            (vec![], Some("InvalidRank".into()))
        );
    }
}

#[test]
fn invalid_kir_is_rejected_before_consuming_a_choice() {
    for (pop, ty) in [
        (Population::Bool, Type::Int),
        (Population::Int(Arc::new(IntegerSet::all())), Type::Int),
        (Population::Int(Arc::new(IntegerSet::default())), Type::Int),
    ] {
        let ir = Program(vec![
            Step {
                span: Span(0, 1),
                ty: Some(Type::Bool),
                inst: Inst::Draw(Population::Bool),
            },
            Step {
                span: Span(1, 2),
                ty: Some(ty),
                inst: Inst::Draw(pop),
            },
        ]);
        let mut choices = Choices::from_ranks([1.into()]);
        assert_eq!(
            ir.interpret_with(std::io::sink(), &mut choices)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidData
        );
        assert_eq!(
            choices.draw(&Population::Bool).unwrap(),
            kakoi_core::ir::Value::Bool(true)
        );
    }
}

#[test]
fn invalid_domains_and_counted_draws_are_not_executable() {
    for (expr, code) in [
        ("?int", "InvalidDomain"),
        ("?int[1..0]", "InvalidDomain"),
        ("2?int[1..6]", "UnsupportedCore"),
        ("?char", "UnsupportedCore"),
    ] {
        let src = format!("fn main(){{if(false){{print({expr});}}}}");
        assert_eq!(check(src.as_bytes()).unwrap_err().code, code, "{expr}");
    }
    let src = b"type Red=int[0];type Blue=int[0];fn main(){let r:Red=?Blue;}";
    assert_eq!(check(src).unwrap_err().code, "WrongType");
}

#[test]
fn valid_draw_initializes_a_loop_carried_register() {
    let body = "var x:int=?int[0..1];for(i in int[1..3]){print(x);x=i;}print(x);";
    assert_eq!(execute(body, &[0]), (b"0\n1\n2\n3\n".to_vec(), None));
}
