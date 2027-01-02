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
fn invalid_kir_does_not_write_a_trace_header() {
    const CHILD: &str = "KAKOI_INVALID_TRACE_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let ir = Program(vec![Step {
            span: Span(0, 1),
            ty: Some(Type::Int),
            inst: Inst::Draw(Population::Bool),
        }]);
        let mut choices = Choices::from_env();
        assert_eq!(
            ir.interpret_with(std::io::sink(), &mut choices)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidData
        );
        return;
    }
    let path = std::env::temp_dir().join(format!("kakoi-invalid-trace-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "invalid_kir_does_not_write_a_trace_header"])
        .env(CHILD, "1")
        .env("KAKOI_TRACE_OUT", &path)
        .env_remove("KAKOI_TRACE_IN")
        .status()
        .unwrap();
    assert!(status.success());
    assert!(!path.exists());
}

#[test]
fn invalid_draw_domains_are_not_executable() {
    for (expr, code) in [
        ("?int", "InvalidDomain"),
        ("?int[1..0]", "InvalidDomain"),
        ("0?int", "InvalidDomain"),
        ("0?int[1..0]", "InvalidDomain"),
        ("?char", "ResourceLimit"),
    ] {
        let src = format!("fn main(){{if(false){{print({expr});}}}}");
        assert_eq!(check(src.as_bytes()).unwrap_err().code, code, "{expr}");
    }
    let src = b"type Red is int[0];type Blue is int[0];fn main(){let r:Red=?Blue;}";
    assert_eq!(check(src).unwrap_err().code, "WrongType");
}

#[test]
fn counted_draws_are_independent_and_zero_still_checks_the_domain() {
    assert_eq!(
        execute("print(3?Die,0?Die,?bool);", &[0, 5, 1, 1]),
        (b"[1, 6, 2] [] true\n".to_vec(), None)
    );
    assert_eq!(
        execute("print(0?Die);print(?bool);", &[0]),
        (b"[]\nfalse\n".to_vec(), None)
    );
}

#[test]
fn weighted_enum_draws_use_only_admitted_weights() {
    let src = br#"type Rarity is enum{Normal @weight(70),Rare @weight(25),Legendary @weight(5)};
        type Pick is Rarity where value != Rarity.Normal;
        fn main(){print(?Rarity,?Rarity,?Pick,?Pick,3?Rarity);}"#;
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(
        &mut out,
        &mut Choices::from_ranks([0, 99, 24, 29, 69, 70, 95].map(BigInt::from)),
    )
    .unwrap();
    assert_eq!(
        out,
        b"Normal Legendary Rare Legendary [Normal, Rare, Legendary]\n"
    );
    let bad = b"type Bad is enum{No @weight(0)};fn main(){}";
    assert_eq!(check(bad).unwrap_err().code, "InvalidDeclaration");
}

#[test]
fn every_weighted_rank_maps_to_its_expected_variant() {
    let source = b"type E is enum{A @weight(70),B @weight(25),C @weight(5)};type P is E where value!=E.A;fn main(){print(?E,?P);}";
    let program = check(source).unwrap();
    for rank in 0..100 {
        for filtered in 0..30 {
            let mut output = Vec::new();
            program
                .interpret_with(
                    &mut output,
                    &mut Choices::from_ranks([rank.into(), filtered.into()]),
                )
                .unwrap();
            let first = if rank < 70 {
                "A"
            } else if rank < 95 {
                "B"
            } else {
                "C"
            };
            let second = if filtered < 25 { "B" } else { "C" };
            assert_eq!(output, format!("{first} {second}\n").as_bytes());
        }
    }
}

#[test]
fn random_correction_draws_only_for_invalid_values() {
    let src = b"type Die is int[1..3]=>random;fn main(){let a:Die=2;let b:Die=9;print(a,b,?bool);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([2.into(), 1.into()]))
        .unwrap();
    assert_eq!(out, b"2 3 true\n");
}

#[test]
fn random_correction_branches_before_consuming_choices() {
    let src = b"type Die is int[1..3]=>random;fn main(){let x:int=?int[1..4];let d:Die=x;print(d,?bool);}";
    let ir = check(src).unwrap();
    for (ranks, expected) in [(&[0, 1][..], "1 true\n"), (&[3, 2, 1][..], "3 true\n")] {
        let mut out = Vec::new();
        ir.interpret_with(
            &mut out,
            &mut Choices::from_ranks(ranks.iter().copied().map(BigInt::from)),
        )
        .unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn random_correction_preserves_proven_valid_input_facts() {
    let source = b"type D is int[1..3]=>random;fn main(){let a:D=2;let x:int[2]=base(a);let n:int=?int[2];let b:D=n;let y:int[2]=base(b);print(x,y,?bool);}";
    let program = check(source).unwrap();
    let mut out = Vec::new();
    program
        .interpret_with(&mut out, &mut Choices::from_ranks([0.into(), 1.into()]))
        .unwrap();
    assert_eq!(out, b"2 2 true\n");
    let mixed = b"type D is int[1..3]=>random;fn main(){let n:int=?int[2|9];let b:D=n;let y:int[2]=base(b);}";
    assert_eq!(check(mixed).unwrap_err().code, "MissingEvidence");
    let array = b"type A is array<int[1..2]>[len:1]=>random;fn main(){let x:A=[1];let y:int[1]=x[0];print(y);}";
    let program = check(array).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1\n");
    let filtered = b"type D is int[1..3] where value!=3=>random;fn main(){let n:int=?int[1..2];let x:D=n;let y:int[1..2]=base(x);print(y);}";
    let program = check(filtered).unwrap();
    for rank in 0..2 {
        let mut output = Vec::new();
        program
            .interpret_with(&mut output, &mut Choices::from_ranks([rank.into()]))
            .unwrap();
        assert_eq!(output, format!("{}\n", rank + 1).as_bytes());
    }
    let support = b"type P is int[1..2] where value==1;type U is P|int[3];type R is U=>random;fn main(){let n:int=?int[9];let x:R=n;let y:int[1|3]=base(x);print(y);}";
    let program = check(support).unwrap();
    for (rank, expected) in [(0, b"1\n".as_slice()), (1, b"3\n".as_slice())] {
        let mut output = Vec::new();
        program
            .interpret_with(
                &mut output,
                &mut Choices::from_ranks([0.into(), rank.into()]),
            )
            .unwrap();
        assert_eq!(output, expected);
    }
}

#[test]
fn aggregate_enum_weights_do_not_change_uniformity() {
    let src = b"type E is enum{A @weight(70),B @weight(25),C @weight(5)};type One is array<E>[len:1];fn main(){print(?One,?One,?One);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(
        &mut out,
        &mut Choices::from_ranks([0, 1, 2].map(BigInt::from)),
    )
    .unwrap();
    assert_eq!(out, b"[A] [B] [C]\n");
}

#[test]
fn draws_apply_boolean_predicates() {
    let src = b"type Yes is bool where value;fn main(){print(?Yes,0?Yes,?Yes);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([0, 0].map(BigInt::from)))
        .unwrap();
    assert_eq!(out, b"true [] true\n");
}

#[test]
fn random_corrections_are_not_pure_predicate_helpers() {
    let src = b"type D is int[0..1]=>random;fn helper(n:int)->int{return base(D(n));}type T is int where helper(value)>=0;fn main(){}";
    let errors = kakoi_core::validate(src).unwrap_err();
    assert!(
        errors.iter().any(|e| e.code == "InvalidEffect"),
        "{errors:?}"
    );
}

#[test]
fn provably_valid_random_constructions_remain_pure() {
    for source in [
        "type E is enum{A,B};type P is E where value!=E.A=>random;fn f()->bool{return P.B==P.B;}type Q is E where f();fn main(){print(?Q);}",
        "type D is int[1..2]=>random;fn f()->bool{return base(D(1+0))==1;}type T is int where f();fn main(){print(0 in T);}",
        "type E is enum{A,B};type P is E where value!=E.A=>random;fn f()->bool{return true||P.A==P.B;}type Q is E where f();fn main(){print(?Q);}",
    ] {
        assert!(
            check(source.as_bytes()).is_ok(),
            "{source}: {:?}",
            check(source.as_bytes()).err()
        );
    }
    for source in [
        "type E is enum{A,B};type P is E where value!=E.A=>random;fn f()->bool{return P.A==P.B;}type Q is E where f();fn main(){print(?Q);}",
        "type D is int[1..2]=>random;fn f()->bool{return base(D(1-1))==1;}type T is int where f();fn main(){print(0 in T);}",
    ] {
        let errors = kakoi_core::validate(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|error| error.code == "InvalidEffect"),
            "{source}: {errors:?}"
        );
    }
}

#[test]
fn composite_corrections_use_the_complete_admissible_domain() {
    let src = b"type Pair is array<int[1..3]>[len:2,unique:true]=>random;fn main(){let a:Pair=[1,2];let b:Pair=[1,1];print(a,b,?bool);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([3, 1].map(BigInt::from)))
        .unwrap();
    assert_eq!(out, b"[1, 2] [2, 3] true\n");
}

#[test]
fn finite_record_draws_can_be_selected() {
    let src = b"type R is struct{x:int[1..2];y:bool;};fn main(){let r:R=?R;print(r.x,r.y);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([3.into()]))
        .unwrap();
    assert_eq!(out, b"2 true\n");
}

#[test]
fn nested_record_draws_cover_each_complete_value() {
    let source = b"type Inner is struct{x:bool;};type Outer is struct{inner:Inner;y:bool;};fn main(){let v:Outer=?Outer;print(v.inner.x,v.y);}";
    let ir = check(source).unwrap();
    for (rank, expected) in [
        (0, "false false\n"),
        (1, "false true\n"),
        (2, "true false\n"),
        (3, "true true\n"),
    ] {
        let mut out = Vec::new();
        ir.interpret_with(&mut out, &mut Choices::from_ranks([rank.into()]))
            .unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn impossible_unique_array_draws_are_rejected_even_when_count_is_zero() {
    for draw in ["?A", "0?A"] {
        let source =
            format!("type A is array<bool>[len:3,unique:true];fn main(){{print({draw});}}");
        assert_eq!(check(source.as_bytes()).unwrap_err().code, "InvalidDomain");
    }
}

#[test]
fn random_enum_correction_uses_filtered_weights() {
    let src = b"type R is enum{A @weight(70),B @weight(25),C @weight(5)};type Pick is R where value!=R.A=>random;fn main(){print(Pick(base(R.A)),Pick(base(R.B)));}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([29.into()]))
        .unwrap();
    assert_eq!(out, b"C B\n");
}

#[test]
fn enum_variant_construction_applies_its_declared_policy() {
    let src = b"type R is enum{A @weight(70),B @weight(25),C @weight(5)};type Pick is R where value!=R.A=>random;fn main(){print(Pick.A,Pick.B,?bool);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(
        &mut out,
        &mut Choices::from_ranks([29, 1].map(BigInt::from)),
    )
    .unwrap();
    assert_eq!(out, b"C B true\n");
}

#[test]
fn weighted_refinement_can_reference_a_sibling_enum_alias() {
    let src = b"type R is enum{A @weight(2),B @weight(1)};type Alias is R;type Pick is R where value!=base(Alias.A);fn main(){print(?Pick);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([0.into()]))
        .unwrap();
    assert_eq!(out, b"B\n");
}

#[test]
fn random_policy_accepts_a_forward_enum_alias_in_a_predicate() {
    let src = b"type R is enum{A @weight(2),B @weight(1)};type Pick is R where value!=base(Alias.A)=>random;type Alias is R;fn main(){print(Pick.A);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([0.into()]))
        .unwrap();
    assert_eq!(out, b"B\n");
}

#[test]
fn random_correction_is_not_a_compile_time_constant_in_functions() {
    let src = b"type D is int[1..2]=>random;fn f()->int{let x:D=0;let y:int[1]=base(x);return y;}fn main(){print(f());}";
    let errors = kakoi_core::validate(src).unwrap_err();
    assert!(
        errors.iter().any(|error| error.code == "MissingEvidence"),
        "{errors:?}"
    );
}

#[test]
fn pure_refinement_of_a_random_corrected_type_is_allowed() {
    let src = b"type D is int[1..2]=>random;type P is D where value>1;fn main(){print(?P);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([0.into()]))
        .unwrap();
    assert_eq!(out, b"2\n");
}

#[test]
fn known_valid_random_policy_does_not_make_a_helper_impure() {
    let src = b"type D is int[1..2]=>random;fn helper()->int{let x:D=1;return base(x);}type P is int where helper()>0;fn main(){print(1 in P);}";
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(out, b"true\n");
}

#[test]
fn unrelated_enum_definitions_remain_incompatible() {
    let src = b"type A is enum{X};type B is enum{X};fn main(){let value:B=base(A.X);}";
    let errors = kakoi_core::validate(src).unwrap_err();
    assert!(
        errors.iter().any(|error| error.code == "WrongType"),
        "{errors:?}"
    );
}

#[test]
fn finite_composite_draws_use_one_uniform_rank() {
    let src = br#"type Letter is char['a'|'b'];
        type Word is string[len:1..2,chars:Letter];
        type Pair is array<int[1..2]>[len:2,unique:true];
        fn main(){print(?Word,?Pair);}"#;
    let ir = check(src).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([5.into(), 1.into()]))
        .unwrap();
    assert_eq!(out, b"bb [2, 1]\n");
}

#[test]
fn finite_predicate_sets_work_for_draws_and_random_replacement() {
    let source = b"type P is int[1..2] where value==1;type U is P|int[3];type R is U=>random;fn main(){print(U::size,0?U,?U,R(9));}";
    let program = check(source).unwrap();
    let mut out = Vec::new();
    program
        .interpret_with(&mut out, &mut Choices::from_ranks([1.into(), 0.into()]))
        .unwrap();
    assert_eq!(out, b"2 [] 3 1\n");
}

#[test]
fn random_policy_distinguishes_missing_evidence_from_invalid_domain() {
    for (source, code) in [
        (
            "type T is int where value>0=>random;fn main(){}",
            "MissingEvidence",
        ),
        ("type T is int=>random;fn main(){}", "InvalidDomain"),
        ("type T is int[2..1]=>random;fn main(){}", "InvalidDomain"),
    ] {
        assert_eq!(check(source.as_bytes()).unwrap_err().code, code, "{source}");
    }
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
fn record_field_corrections_are_finalized_in_source_order() {
    let prefix = "type D is int[1..2]=>random;type R is struct{a:D;b:bool;};";
    for (body, expected) in [
        ("{a:9,b:?bool}", "1 true\n"),
        ("{b:?bool,a:9}", "2 false\n"),
        ("{a:1,b:?bool}", "1 false\n"),
    ] {
        let source = format!("{prefix}fn main(){{let r:R={body};print(r.a,r.b);}}");
        let ir = check(source.as_bytes()).unwrap();
        let mut output = Vec::new();
        ir.interpret_with(&mut output, &mut Choices::from_ranks([0.into(), 1.into()]))
            .unwrap();
        assert_eq!(output, expected.as_bytes(), "{source}");
    }
}

#[test]
fn standalone_record_fields_are_finalized_before_the_next_entry() {
    let prefix = "type D is int[1..2]=>random;";
    for (entries, expected) in [
        ("a:D(2)+1,b:?bool", "{1, true}\n"),
        ("b:?bool,a:D(2)+1", "{2, false}\n"),
    ] {
        let source = format!("{prefix}fn main(){{print({{{entries}}});}}");
        let ir = check(source.as_bytes()).unwrap();
        let mut output = Vec::new();
        ir.interpret_with(&mut output, &mut Choices::from_ranks([0.into(), 1.into()]))
            .unwrap();
        assert_eq!(output, expected.as_bytes(), "{source}");
    }
    let source = format!("{prefix}fn main(){{print({{a:D(2)+1,b:?bool}});}}");
    let ir = check(source.as_bytes()).unwrap();
    let mut choices = Choices::from_ranks([(-1).into(), 1.into()]);
    assert_eq!(
        ir.interpret_with(std::io::sink(), &mut choices)
            .unwrap_err()
            .to_string(),
        "InvalidRank"
    );
    assert_eq!(
        choices.draw(&Population::Bool),
        Ok(kakoi_core::ir::Value::Bool(true))
    );
}

#[test]
fn function_arguments_are_finalized_before_the_next_argument() {
    let source = b"type D is int[1..2]=>random;fn f(a:D,b:bool)->int{print(a,b);return 3;}fn main(){print(f(9,?bool));}";
    let ir = check(source).unwrap();
    let mut output = Vec::new();
    ir.interpret_with(&mut output, &mut Choices::from_ranks([0.into(), 1.into()]))
        .unwrap();
    assert_eq!(output, b"1 true\n3\n");

    let mut choices = Choices::from_ranks([(-1).into(), 1.into()]);
    assert_eq!(
        ir.interpret_with(std::io::sink(), &mut choices)
            .unwrap_err()
            .to_string(),
        "InvalidRank"
    );
    assert_eq!(
        choices.draw(&Population::Bool),
        Ok(kakoi_core::ir::Value::Bool(true))
    );
}

#[test]
fn unbounded_draws_preserve_domain_and_type_diagnostics() {
    for (ty, code) in [
        ("int[1..]", "InvalidDomain"),
        ("int[..0]", "InvalidDomain"),
        ("All[1.. step 2]", "InvalidDomain"),
        ("Sparse[..5]", "InvalidDomain"),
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

#[test]
fn random_correction_preserves_composite_support_projections() {
    let source = b"type A is array<int[1..3]>[len:2,sorted:asc,unique:true]=>random;fn main(){let x:A=[1,1];let n:int[1..2]=x[0];print(n);}";
    assert!(check(source).is_ok(), "{:?}", check(source).err());
}

#[test]
fn nested_random_corrections_cannot_hide_in_predicate_helpers() {
    let declarations = "type D is int[1..2]=>random;type A is array<D>;type Alias is A;type R is struct{x:D;};type Wrap is struct{row:Alias;};";
    for body in [
        "let a:array<D>=[9];",
        "let a:A=[9];",
        "let a:Alias=[9];",
        "let a:R={x:9};",
        "let a:Wrap={row:[9]};",
        "let a:Alias=Alias([9]);",
    ] {
        let source = format!(
            "{declarations}fn f()->bool{{{body}return true;}}type T is int where f();fn main(){{print(0 in T);}}"
        );
        let errors = kakoi_core::validate(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|error| error.code == "InvalidEffect"),
            "{source}: {errors:?}"
        );
    }
    for body in [
        "let a:array<D>=[1];",
        "let a:A=[1,2];",
        "let a:Alias=[];",
        "let a:R={x:1};",
        "let a:Wrap={row:[1]};",
    ] {
        let source = format!(
            "{declarations}fn f()->bool{{{body}return true;}}type T is int where f();fn main(){{print(0 in T);}}"
        );
        let program =
            check(source.as_bytes()).unwrap_or_else(|error| panic!("{source}: {error:?}"));
        let mut output = Vec::new();
        program
            .interpret_with(&mut output, &mut Choices::from_ranks([]))
            .unwrap();
        assert_eq!(output, b"true\n");
    }
}

#[test]
fn function_metadata_uses_complete_admitted_set() {
    let source = b"type P is int[1..2] where value==1;type U is P|int[3];fn f()->int{return U::size;}fn main(){print(U::size,f());}";
    let ir = check(source).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(out, b"2 2\n");

    let source = b"type E is enum{A @weight(2),B,C};type Alias is E;type P is E where value!=base(Alias.A);fn f()->int{let n:int[2]=P::size;return n;}fn main(){print(P::size,f());}";
    let ir = check(source).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(out, b"2 2\n");

    let source = b"type E is enum{A @weight(2),B,C};type Alias is E;type P is E where value!=base(Alias.A);fn main(){print(P::size);}";
    let ir = check(source).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(&mut out, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(out, b"2\n");
}

#[test]
fn enum_aliases_remain_available_in_set_operands_and_aggregates() {
    let source = b"type E is enum{A @weight(2),B,C};type Alias is E;type P is E where value!=base(Alias.A);type Q is E where value!=E.C;type U is P|Q;type R is struct{e:P;};type S is R;type RU is R|S;type A is array<P>[len:1];type B is A;type AU is A|B;fn main(){let r:RU=?RU;let a:AU=?AU;print(U::size,?U,?U,?U,r.e,a[0]);}";
    let ir = check(source).unwrap();
    let mut out = Vec::new();
    ir.interpret_with(
        &mut out,
        &mut Choices::from_ranks([0, 1, 0, 2, 3].map(BigInt::from)),
    )
    .unwrap();
    assert_eq!(out, b"3 A B C B C\n");
}

#[test]
fn flow_uses_the_exact_filtered_metadata_value() {
    for (predicate, member, invalid, valid) in [
        ("value!=2", "size", "0|3", "0|2"),
        ("value>1", "min", "0|1", "0|2"),
        ("value<3", "max", "0|3", "0|2"),
    ] {
        let build = |target: &str| {
            format!(
                "type P is int[1..3] where {predicate};fn f(b:bool)->int{{let mut n:int=0;if(b){{n=base(P::{member});}}let x:int[{target}]=n;return x;}}fn main(){{print(f(true));}}"
            )
        };
        let invalid_source = build(invalid);
        let errors = kakoi_core::validate(invalid_source.as_bytes()).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| matches!(error.code, "ConstraintViolation" | "MissingEvidence")),
            "{invalid_source}: {errors:?}"
        );
        let valid_source = build(valid);
        let ir = check(valid_source.as_bytes())
            .unwrap_or_else(|error| panic!("{valid_source}: {error:?}"));
        let mut output = Vec::new();
        ir.interpret_with(&mut output, &mut Choices::from_ranks([]))
            .unwrap();
        assert_eq!(output, b"2\n");
    }
    let source = b"type P is int[1..3] where value!=2;fn main(){let mut n:int=0;for(i in int[0..1]){if(?bool){n=P::size;}}let x:int[0|3]=n;print(x);}";
    assert!(check(source).is_err());
}

#[test]
fn set_stage_writes_require_real_membership_evidence() {
    let prefix = "type P is int[1..2] where value==1;type U is P|int[3];";
    for body in [
        "let x:U=2;",
        "let n:int=?int[1..3];let x:U=n;",
        "let mut n:int=1;if(?bool){n=2;}let x:U=n;",
    ] {
        let source = format!("{prefix}fn main(){{{body}}}");
        let errors = kakoi_core::validate(source.as_bytes()).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| matches!(error.code, "ConstraintViolation" | "MissingEvidence")),
            "{source}: {errors:?}"
        );
    }
    for body in [
        "let x:U=1;print(x in U);",
        "let x:U=?U;print(x in U);",
        "let x:U[1..3]=?U;print(x in U);",
        "let n:int=?int[1..3];if(n in U){let x:U=n;print(x in U);}",
    ] {
        let source = format!("{prefix}fn main(){{{body}}}");
        let ir = check(source.as_bytes()).unwrap_or_else(|error| panic!("{source}: {error:?}"));
        let mut out = Vec::new();
        ir.interpret_with(&mut out, &mut Choices::from_ranks([0.into()]))
            .unwrap();
        assert_eq!(out, b"true\n", "{source}");
    }
}

#[test]
fn exact_odds_preserves_independence_and_short_circuit_paths() {
    let cases = [
        ("odds { ?Die + ?Die == 7 }", "1/6\n"),
        ("odds { let x:Die=?Die; x+x==7 }", "0\n"),
        ("odds { ?bool && ?Die == 1 }", "1/12\n"),
        ("odds { true }", "1\n"),
        ("odds { ?Rarity == Rarity.C }", "1/20\n"),
        ("odds { ?Die == 1 || ?Die == 1 }", "11/36\n"),
    ];
    for (expr, expected) in cases {
        let source = format!(
            "type Die is int[1..6];type Rarity is enum{{A @weight(70),B @weight(25),C @weight(5)}};fn main(){{print({expr});}}"
        );
        let program =
            check(source.as_bytes()).unwrap_or_else(|error| panic!("{source}: {error:?}"));
        let mut output = Vec::new();
        program
            .interpret_with(&mut output, &mut Choices::from_ranks([]))
            .unwrap();
        assert_eq!(output, expected.as_bytes(), "{source}");
    }
}

#[test]
fn odds_rejects_failing_paths_and_runtime_captures() {
    for (body, code) in [
        ("odds { 1 / ?int[0..1] == 1 }", "InvalidOdds"),
        ("odds { ?int == 1 }", "InvalidDomain"),
        ("odds { d == 1 }", "InvalidOdds"),
    ] {
        let source = format!("fn main(){{let d:int=?int[1..2];print({body});}}");
        assert_eq!(check(source.as_bytes()).unwrap_err().code, code, "{source}");
    }
    let source = b"type D is int[1..2]=>random;fn main(){print(odds{D(9)==1});}";
    assert_eq!(check(source).unwrap_err().code, "InvalidEffect");

    let source = b"fn main(){print(odds{1/?int[0..1]==1});}";
    let error = check(source).unwrap_err();
    assert_eq!(error.code, "InvalidOdds");
    assert!(
        error.message.contains("ranks [0]: ZeroDivisor"),
        "{error:?}"
    );

    let source = b"fn main(){print(odds{missing==1});}";
    let error = check(source).unwrap_err();
    assert_eq!(error.code, "UnknownName");
    assert_eq!(&source[error.span.0..error.span.1], b"missing");

    let source = b"fn f(x:int)->rational{return odds{?int[1..2]==x};}fn main(){print(f(1));}";
    assert_eq!(check(source).unwrap_err().code, "InvalidOdds");

    let source = b"fn main(){for(i in int[1..2]){print(odds{?int[1..2]==i});}}";
    assert_eq!(check(source).unwrap_err().code, "InvalidOdds");
}

#[test]
fn odds_distinguishes_type_names_from_runtime_values() {
    let source = b"type Die is int[1..6];fn main(){let Die:int=?int[1..2];print(odds{?Die==1});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([0.into()]))
        .unwrap();
    assert_eq!(output, b"1/6\n");

    let source = b"fn main(){let x:int=?int[0..1];print(odds{let x:int=1;x==1});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([0.into()]))
        .unwrap();
    assert_eq!(output, b"1\n");

    let source =
        b"fn main(){let x:int=?int[0..1];print(odds{let x:int=1;odds{x==1}==rational(1)});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([0.into()]))
        .unwrap();
    assert_eq!(output, b"1\n");

    let source = b"fn main(){print(odds{let __odds_event:bool=?bool;__odds_event});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1/2\n");

    let source = b"fn main(){let p:rational=odds{true};print(odds{p==rational(1)});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1\n");

    use std::fmt::Write as _;
    let mut bindings = String::new();
    for i in 0..50 {
        write!(bindings, "let x{i}:rational=odds{{true}};").unwrap();
    }
    let source = format!("fn main(){{{bindings}print(odds{{x49==rational(1)}});}}");
    let program = check(source.as_bytes()).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1\n");
}

#[test]
fn odds_captures_only_closed_immutable_values() {
    let source = b"type Die is int[1..6];fn main(){let one:int=1;let target:int=one;print(odds{?Die==target});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1/6\n");

    let source = b"type Die is int[1..6];fn main(){let target:Die=?Die;print(odds{?Die==target});}";
    assert_eq!(check(source).unwrap_err().code, "InvalidOdds");

    let source =
        b"type Die is int[1..6];fn main(){if(true){let target:int=2;print(odds{?Die<target});}}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1/6\n");

    let source = b"type Die is int[1..6];fn main(){let target:int=1;if(true){let target:int=2;print(odds{?Die<target});}}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1/6\n");

    let source = b"type Die is int[1..6];fn main(){let target:int=1;if(true){let target:Die=?Die;print(odds{?Die<target});}}";
    assert_eq!(check(source).unwrap_err().code, "InvalidOdds");
}

#[test]
fn odds_reports_an_exhausted_model_without_approximating() {
    let source = b"fn main(){print(odds{?int[0..100001]==0});}";
    assert_eq!(check(source).unwrap_err().code, "ResourceLimit");
}

#[test]
fn odds_accepts_pure_helpers_but_rejects_hidden_randomness() {
    let source =
        b"fn positive(x:int)->bool{return x>0;}fn main(){print(odds{positive(?int[0..1])});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1/2\n");

    let source = b"fn hidden()->bool{return ?bool;}fn main(){print(odds{hidden()});}";
    assert_eq!(check(source).unwrap_err().code, "InvalidEffect");

    for source in [
        &b"fn change()->bool{let mut x:int=0;x=1;return true;}fn main(){print(odds{change()});}"[..],
        &b"fn noisy()->bool{print(1);return true;}fn main(){print(odds{noisy()});}"[..],
    ] {
        assert_eq!(check(source).unwrap_err().code, "InvalidEffect");
    }

    let source = b"fn chance()->rational{return odds{?bool};}fn main(){print(odds{chance()==rational(1)/rational(2)});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1\n");

    let source = b"fn f()->bool{return odds{f()}==rational(1);}fn main(){print(f());}";
    assert_eq!(check(source).unwrap_err().code, "ResourceLimit");
}

#[test]
fn odds_can_use_an_independent_nested_probability() {
    let source =
        b"fn main(){print(odds{?bool && odds{?int[1..2]==1} == rational(1)/rational(2)});}";
    let program = check(source).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(&mut output, &mut Choices::from_ranks([]))
        .unwrap();
    assert_eq!(output, b"1/2\n");
}

#[test]
fn odds_preserves_the_span_of_an_adjacent_operator() {
    for source in [
        &b"fn main(){print(odds{true}+1);}"[..],
        &b"fn main(){print(1+odds{true});}"[..],
    ] {
        let error = check(source).unwrap_err();
        assert_eq!(error.code, "InvalidOperation");
        assert_eq!(&source[error.span.0..error.span.1], b"+");
    }
}

#[test]
fn independent_diagnostics_take_priority_over_odds_model_errors() {
    let source = b"fn main(){let x:int=1;let x:int=2;print(odds{x==2});}";
    let error = check(source).unwrap_err();
    assert_eq!(error.code, "DuplicateBinding");
    assert_eq!(&source[error.span.0..error.span.1], b"x");

    let source = b"fn main(){let x:int=missing;print(odds{1/?int[0..1]==1});}";
    let error = check(source).unwrap_err();
    assert_eq!(error.code, "UnknownName");
    assert_eq!(&source[error.span.0..error.span.1], b"missing");

    let source = b"fn main(){print(rational(1)/odds{1/?int[0..1]==1});}";
    assert_eq!(check(source).unwrap_err().code, "InvalidOdds");

    let source = b"fn f()->rational{let x:int=1;let x:int=2;return odds{x==2};}";
    assert_eq!(
        kakoi_core::validate_declarations(source).unwrap_err()[0].code,
        "DuplicateBinding"
    );
}

#[test]
fn odds_in_a_type_predicate_does_not_recursively_expand_its_own_declaration() {
    let source = b"type T is int where odds{true}==rational(1);fn main(){}";
    assert!(check(source).is_ok());

    let source = b"type T is int[1..2] where odds{?T==1}>rational(0);fn main(){}";
    assert_eq!(check(source).unwrap_err().code, "InvalidOdds");
}
