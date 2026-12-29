use kakoi_core::{
    BigInt, Span, check,
    integer_set::IntegerSet,
    ir::{Inst, Program, Step, Type},
    sampling::{Choices, Population},
};
use std::sync::Arc;

fn execute(body: &str, ranks: &[i64]) -> (Vec<u8>, Option<String>) {
    let source = format!("type Die is int[1..6];type Flag is bool;fn main(){{{body}}}");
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
    let src = "fn main(){print('海');let unused:int=?int[1];let x:bool=?bool;print(x,x);}";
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
    let body = "let mut x:int=0;if(?Flag){x=base(?Die);}else if(?bool){x=7;}else{x=9;}print(x,?int[1..3]);";
    for (ranks, expected) in [
        (&[1, 3, 1][..], "4 2\n"),
        (&[0, 1, 0], "7 1\n"),
        (&[0, 0, 2], "9 3\n"),
    ] {
        assert_eq!(execute(body, ranks), (expected.as_bytes().to_vec(), None));
    }
    let src = b"type T is int[1..3]=>wrap;fn main(){let mut n:T=?int[-1..4];for(i in int[1..2]){if(?bool){n+=?int[1..3];}print(n);}print(T(?int[0]));}";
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
    let src = b"type Red is int[0];type Blue is int[0];fn main(){let r:Red=?Blue;}";
    assert_eq!(check(src).unwrap_err().code, "WrongType");
}

#[test]
fn valid_draw_initializes_a_loop_carried_register() {
    let body = "let mut x:int=?int[0..1];for(i in int[1..3]){print(x);x=i;}print(x);";
    assert_eq!(execute(body, &[0]), (b"0\n1\n2\n3\n".to_vec(), None));
}

#[test]
fn rank_source_advances_only_when_a_draw_executes() {
    let calls = std::cell::Cell::new(0);
    let ranks = [0, 0, 1]
        .into_iter()
        .map(BigInt::from)
        .inspect(|_| calls.set(calls.get() + 1));
    let mut choices = Choices::from_ranks(ranks);
    let run = |src: &[u8], stream: &mut Choices| {
        check(src).unwrap().interpret_with(std::io::sink(), stream)
    };
    run(b"fn main(){print(true||?bool);}", &mut choices).unwrap();
    assert_eq!(calls.get(), 0);
    let error = run(
        b"fn main(){if(?bool){print(?bool);}print(1/?int[0..1],?bool);}",
        &mut choices,
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "ZeroDivisor");
    assert_eq!(calls.get(), 2);
    assert_eq!(
        choices.draw(&Population::Bool),
        Ok(kakoi_core::ir::Value::Bool(true))
    );
    assert_eq!(calls.get(), 3);
}

#[test]
fn unbounded_draws_preserve_domain_and_type_diagnostics() {
    for (ty, code) in [
        ("int[1..]", "InvalidDomain"),
        ("int[..0]", "InvalidDomain"),
        ("All[1.. step 2]", "InvalidDomain"),
        ("Sparse[..5]", "InvalidDomain"),
        ("Finite[1..]", "UnsupportedCore"),
        ("int[1..4 step 2]", "UnsupportedCore"),
        ("All['a'..]", "InvalidDeclaration"),
        ("Missing[1..]", "UnknownType"),
    ] {
        let src = format!(
            r"type All is int;type Sparse is int \ int[3];type Finite is int[1..3];fn main(){{if(false){{print(?{ty});}}}}"
        );
        for err in [
            check(src.as_bytes()).unwrap_err(),
            kakoi_core::validate(src.as_bytes()).unwrap_err().remove(0),
        ] {
            assert_eq!(err.code, code, "{ty}");
            if code == "InvalidDomain" {
                assert_eq!(&src[err.span.0..err.span.1], "?");
            }
        }
    }
}

#[test]
fn check_and_build_enforce_the_same_block_budget_with_draws() {
    let src = format!(
        "fn main(){{let unused:bool=?bool;print({}true);}}",
        "true&&false,".repeat(1100)
    );
    let build = check(src.as_bytes()).unwrap_err();
    assert_eq!(build.code, "ResourceLimit");
    assert_eq!(kakoi_core::validate(src.as_bytes()).unwrap_err(), [build]);
}

#[test]
fn kir_shares_populations_without_sharing_draws() {
    let values = (0..256)
        .map(|n| (n * 2).to_string())
        .collect::<Vec<_>>()
        .join("|");
    let src = format!(
        "type A is int[{values}];fn main(){{{}print(?int[{values}]);}}",
        "print(?A);".repeat(128)
    );
    let ir = check(src.as_bytes()).unwrap();
    let dump = ir.to_string();
    assert_eq!(dump.matches("draw ").count(), 129);
    assert_eq!(dump.matches("510..510").count(), 1);
    assert_eq!(ir.to_string(), dump);
}

#[test]
fn draw_refinements_are_strict_until_a_constructor_corrects() {
    let src = "type A is int[1..4]=>bounce;fn main(){let x:A[1..2]=A(?A[1..2]+?int[6]);print(x);}";
    let ir = check(src.as_bytes()).unwrap();
    for rank in [0, 1] {
        let mut out = vec![];
        ir.interpret_with(&mut out, &mut Choices::from_ranks([rank.into(), 0.into()]))
            .unwrap();
        assert_eq!(out, format!("{}\n", rank + 1).as_bytes());
    }
    let raw = src.replace("=A(", "=(");
    assert_eq!(
        check(raw.as_bytes()).unwrap_err().code,
        "ConstraintViolation"
    );
}
