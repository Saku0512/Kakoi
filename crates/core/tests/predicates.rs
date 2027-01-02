use kakoi_core::{check_all, validate_declarations};

fn codes(source: &str) -> Vec<&'static str> {
    check_all(source.as_bytes())
        .unwrap_err()
        .into_iter()
        .map(|d| d.code)
        .collect()
}

fn run(source: &str) -> Vec<u8> {
    let program = check_all(source.as_bytes()).unwrap_or_else(|errors| panic!("{errors:?}"));
    program.verify_source(source).unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    output
}

#[test]
fn predicate_uses_candidate_type_and_requires_boolean_result() {
    assert_eq!(
        codes("type T is int where value+1;fn main(){}"),
        ["WrongType"]
    );
    assert_eq!(
        codes("type T is int where value < missing;fn main(){}"),
        ["UnknownName"]
    );
    assert_eq!(
        codes("type T is int where value in Absent;fn main(){}"),
        ["UnknownType"]
    );
    assert!(check_all(b"type T is int where value < 10;fn main(){}").is_ok());
    assert!(
        check_all(b"type T is struct{a:int;b:int;} where { value.a < value.b };fn main(){}")
            .is_ok()
    );
}

#[test]
fn predicate_validation_resolves_forward_helpers_in_both_modes() {
    let source =
        "type T is int where allowed(value);fn allowed(x:int)->bool{return x>0;}fn main(){}";
    assert!(check_all(source.as_bytes()).is_ok());
    assert!(validate_declarations(source.as_bytes()).is_ok());
}

#[test]
fn pure_context_rejects_reachable_effects_and_dependency_cycles() {
    for source in [
        "type T is int where ?bool;fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{print(x);return true;}fn main(){}",
        "type T is int[0..1] where helper(value);fn helper(x:int[0..1])->bool{print(x);return true;}fn main(){}",
        "type Base is int[0];type T is Base where helper(value);fn helper(x:Base)->bool{print(x);return true;}fn main(){}",
        "type T is struct{x:int;} where helper(value.x);fn helper(x:int)->bool{print(x);return true;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{let mut y:int=x;y=1;return true;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{if(x>0){print(x);}return true;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{if(x==1){return true;}print(x);return true;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{return helper(x);}fn main(){}",
        "type T is int where value in T;fn main(){}",
        "type T is char where \"a\" in string[chars:T];fn main(){}",
    ] {
        let diagnostics = check_all(source.as_bytes()).unwrap_err();
        assert_eq!(
            diagnostics[0].code, "InvalidEffect",
            "{source}: {diagnostics:?}"
        );
        assert!(!diagnostics[0].related.is_empty(), "{source}");
    }
}

#[test]
fn skipped_failing_logic_operands_do_not_hide_later_effects() {
    for source in [
        "type T is int where helper(value);fn helper(x:int)->bool{let y:bool=true||1/0>0;print(x);return y;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{if(true||1/0>0){print(x);}return true;}fn main(){}",
    ] {
        let diagnostics = check_all(source.as_bytes()).unwrap_err();
        assert_eq!(
            diagnostics[0].code, "InvalidEffect",
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn statically_skipped_effects_do_not_create_validation_dependencies() {
    for source in [
        "type T is int where false && ?bool;fn main(){}",
        "type T is int where true || (value in T);fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{if(false){print(x);}return true;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{return true;helper(x);}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{for(i in int[1..0]){print(i);}return true;}fn main(){}",
        "type T is int[0] where helper(value);fn helper(x:int[0])->bool{if(x!=0){print(x);}return true;}fn main(){}",
        "type Zero is int[0];type T is Zero where helper(value);fn helper(x:Zero)->bool{if(x!=0){print(x);}return true;}fn main(){}",
        "type T is int where helper(value);fn helper(x:int)->bool{for(i in int[1..2]){let y:int=i+1;}return true;}fn main(){}",
        "type T is int[1..0] where ?bool;fn main(){}",
    ] {
        assert!(check_all(source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn indirect_helper_cycle_reports_the_dependency_path() {
    let source = "type T is int where first(value);fn first(x:int)->bool{return second(x);}fn second(x:int)->bool{return first(x);}fn main(){}";
    for diagnostics in [
        check_all(source.as_bytes()).unwrap_err(),
        validate_declarations(source.as_bytes()).unwrap_err(),
    ] {
        let error = &diagnostics[0];
        assert_eq!(error.code, "InvalidEffect");
        assert!(
            error.message.contains("first -> second -> first"),
            "{error:?}"
        );
        let related = error
            .related
            .iter()
            .map(|note| &source[note.span.0..note.span.1])
            .collect::<Vec<_>>();
        assert!(
            related.contains(&"first") && related.contains(&"second"),
            "{error:?}"
        );
    }
}

#[test]
fn a_definite_earlier_failure_does_not_invent_a_reachable_effect() {
    let source = "type T is int where helper(value);fn helper(x:int)->bool{let z:int=1/0;print(x);return true;}fn main(){}";
    assert_eq!(codes(source), ["ZeroDivisor"]);
}

#[test]
fn closed_predicates_distinguish_false_from_evaluation_failure() {
    assert_eq!(
        codes("type Even is int where value%2==0;fn main(){let n:Even=3;}"),
        ["ConstraintViolation"]
    );
    assert_eq!(
        codes("type Inv is int where 1/value>0;fn main(){let n:Inv=0;}"),
        ["PredicateError"]
    );
    assert!(check_all(b"type T is int where true || 1/value>0;fn main(){let n:T=0;}").is_ok());
    assert_eq!(
        codes("type T is int where false && 1/value>0;fn main(){let n:T=0;}"),
        ["ConstraintViolation"]
    );
    let deferred = codes(
        "type T is int where helper(value);fn helper(x:int)->bool{return x>0;}fn main(){let n:T=0;}",
    );
    assert_eq!(deferred, ["ConstraintViolation"]);

    assert_eq!(
        codes(
            "type T is int where helper(value);fn helper(x:int)->bool{return 1/x>0;}fn main(){let n:T=0;}"
        ),
        ["PredicateError"]
    );
    assert_eq!(
        codes(
            "type T is int where outer(value);fn outer(x:int)->bool{return inner(x);}fn inner(x:int)->bool{let y:int=x;if(y>0){return true;}return false;}fn main(){let n:T=0;}"
        ),
        ["ConstraintViolation"]
    );
    assert_eq!(
        codes(
            "type T is int where helper(value);fn helper(x:int)->bool{if(x>0){let y:int=x;}return false;}fn main(){let n:T=1;}"
        ),
        ["ConstraintViolation"]
    );
}

#[test]
fn closed_scalar_and_record_predicates_execute_after_static_validation() {
    let source = "type Positive is int[0..10] where value>0;type Small is Positive[1..5] where value<5;type R is struct{a:Small;b:int;} where value.a<value.b;fn main(){let r:R={a:3,b:4};print(r.a,r.b);}";
    let program = check_all(source.as_bytes()).unwrap();
    program.verify_source(source).unwrap();
    let mut out = Vec::new();
    program.interpret(&mut out).unwrap();
    assert_eq!(out, b"3 4\n");
    assert!(validate_declarations(b"type Even is int where value%2==0;").is_ok());
    assert_eq!(
        codes("type T is int where value>0;fn main(){let mut x:int=1;let n:T=x;}"),
        ["MissingEvidence"]
    );
    assert_eq!(
        run("type T is int where value>0;fn main(){print(1 in T);}"),
        b"true\n"
    );
}

#[test]
fn record_fields_are_checked_before_the_closed_record_predicate() {
    let bad_predicate = "type R is struct{start:int[0..10];end:int[0..10];} where value.start<value.end;fn main(){let r:R={start:2,end:2};}";
    assert_eq!(codes(bad_predicate), ["ConstraintViolation"]);
    let bad_field = "type R is struct{start:int[0..10];end:int[0..10];} where value.start<value.end;fn main(){let r:R={start:20,end:1};}";
    let errors = check_all(bad_field.as_bytes()).unwrap_err();
    assert_eq!(errors[0].code, "ConstraintViolation");
    assert_eq!(&bad_field[errors[0].span.0..errors[0].span.1], "20");
}

#[test]
fn inherited_predicates_and_later_refinements_are_checked_in_order() {
    let source = "type A is int where 1/value>0;type B is A[1..10];fn main(){let n:B=0;}";
    assert_eq!(codes(source), ["PredicateError"]);
    let dynamic =
        "type A is int where 1/value>0;type B is A[1..10];fn f(x:int){let n:B=x;}fn main(){}";
    assert_eq!(codes(dynamic), ["MissingEvidence"]);
    let nested = "type A is int where 1/value>0;type R is struct{a:A[1..10];} where value.a>0;fn main(){let r:R={a:0};}";
    assert_eq!(codes(nested), ["PredicateError"]);
    let base_first =
        "type A is int[1..10] where 1/value>0;type B is A[1..10];fn main(){let n:B=0;}";
    assert_eq!(codes(base_first), ["ConstraintViolation"]);
    let text = "type A is string[pattern:/a+/] where value==\"aa\";type B is A[suffix:\"b\"];fn main(){let s:B=\"a\";}";
    let errors = check_all(text.as_bytes()).unwrap_err();
    assert_eq!(errors[0].code, "ConstraintViolation");
    assert_eq!(errors[0].related[0].message, "predicate returned false");
}

#[test]
fn integer_predicate_membership_is_closed_and_other_forms_remain_deferred() {
    assert_eq!(
        codes("type Digit is int where value in int[0..9];fn main(){let n:Digit=11;}"),
        ["ConstraintViolation"]
    );
    assert_eq!(
        run("type Digit is int where value in int[0..9];fn main(){let n:Digit=5;print(n);}"),
        b"5\n"
    );
    assert_eq!(
        codes("type S is string where value in string[pattern:/a+/];fn main(){let s:S=\"b\";}"),
        ["UnsupportedCore"]
    );
    assert_eq!(
        codes("type A is int where value>0;type B is int where value in A;fn main(){let n:B=0;}"),
        ["UnsupportedCore"]
    );
}

#[test]
fn dynamic_predicate_membership_executes_after_base_validation() {
    let scalar = "type Positive is int where value>0;
        fn classify(raw:int){print(raw in Positive);}
        fn main(){classify(2);classify(0);}";
    assert_eq!(run(scalar), b"true\nfalse\n");

    let record = "type Raw is struct{start:int;end:int;};
        type Period is struct{start:int[0..10];end:int[0..10];}
            where value.start<value.end;
        fn classify(raw:Raw){print(raw in Period);}
        fn main(){classify({start:1,end:2});classify({start:2,end:2});
            classify({start:20,end:21});}";
    assert_eq!(run(record), b"true\nfalse\nfalse\n");
}

#[test]
fn dynamic_membership_preserves_inherited_stage_order_and_errors() {
    let inherited = "type Nonzero is int where 1/value>0;
        type Positive is Nonzero[1..10];
        fn classify(raw:int){print(raw in Positive);}
        fn main(){classify(0);}";
    let program = check_all(inherited.as_bytes()).unwrap();
    let mut output = Vec::new();
    assert_eq!(
        program.interpret(&mut output).unwrap_err().to_string(),
        "ZeroDivisor"
    );
    assert!(output.is_empty());

    let base_first = "type Positive is int[1..10] where 1/(value-1)>0;
        fn classify(raw:int){print(raw in Positive);}
        fn main(){classify(0);}";
    assert_eq!(run(base_first), b"false\n");
}

#[test]
fn dynamic_predicates_call_nested_pure_helpers_and_propagate_errors() {
    let nested = "type Positive is int where outer(value);
        fn outer(x:int)->bool{return inner(x);}
        fn inner(x:int)->bool{return x>0;}
        fn classify(raw:int){print(raw in Positive);}
        fn main(){classify(2);classify(0);}";
    assert_eq!(run(nested), b"true\nfalse\n");

    let failing = "type Inverse is int where inverse(value);
        fn inverse(x:int)->bool{return 1/x>0;}
        fn classify(raw:int){print(raw in Inverse);}
        fn main(){classify(0);}";
    let program = check_all(failing.as_bytes()).unwrap();
    let mut output = Vec::new();
    assert_eq!(
        program.interpret(&mut output).unwrap_err().to_string(),
        "ZeroDivisor"
    );
    assert!(output.is_empty());
}

#[test]
fn guarded_dynamic_candidates_supply_only_the_matching_write_evidence() {
    let scalar = "type Positive is int where value>0;
        fn keep(raw:int){if(raw in Positive){let value:Positive=raw;print(value);}}
        fn main(){keep(2);keep(0);}";
    assert_eq!(run(scalar), b"2\n");

    let unguarded = "type Positive is int where value>0;
        fn keep(raw:int){let value:Positive=raw;print(value);}
        fn main(){keep(2);}";
    assert_eq!(codes(unguarded), ["MissingEvidence"]);

    let record = "type Period is struct{start:int;end:int;}
            where value.start<value.end;
        fn keep(initial:Period,raw:struct{start:int;end:int;}){
            let mut saved:Period=initial;
            if(raw in Period){saved=raw;}
            print(saved.start,saved.end);
        }
        fn seed()->Period{return {start:1,end:2};}
        fn main(){keep(seed(),{start:3,end:4});
            keep(seed(),{start:5,end:5});keep(seed(),{start:6,end:2});}";
    assert_eq!(run(record), b"3 4\n1 2\n1 2\n");
}

#[test]
fn predicate_witnesses_do_not_survive_reassignment_or_partial_joins() {
    for source in [
        "type Positive is int where value>0;
            fn keep(raw:int){let mut value:int=raw;if(value in Positive){value=0;
                let checked:Positive=value;}}fn main(){}",
        "type Positive is int where value>0;
            fn keep(raw:int,choose:bool){if(choose&&raw in Positive){print(raw);}
                let checked:Positive=raw;}fn main(){}",
    ] {
        assert_eq!(codes(source), ["MissingEvidence"], "{source}");
    }
}

#[test]
fn predicate_witnesses_cover_unrestricted_text_membership() {
    let source = "type Nonempty is string where value!=\"\";
        fn keep(raw:string){if(raw in Nonempty){let value:Nonempty=raw;print(value);}}
        fn main(){keep(\"ok\");keep(\"\");}";
    assert_eq!(run(source), b"ok\n");
}

#[test]
fn main_body_uses_the_same_guarded_predicate_flow_as_helpers() {
    let source = "type Positive is int where value>0;
        fn main(){let mut raw:int=1;if(raw in Positive){let value:Positive=raw;print(value);}}";
    assert_eq!(run(source), b"1\n");
}

#[test]
fn character_domains_with_unchecked_predicates_are_not_guessed() {
    let source = "type C is char where value=='a';type S is string where !(value in string[chars:C]);fn main(){let s:S=\"b\";}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().all(|error| error.code == "UnsupportedCore"),
        "{errors:?}"
    );
}
