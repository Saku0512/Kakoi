use kakoi_core::{
    Span,
    ir::{Inst, Program, Step, Type, Value},
};
use kakoi_core::{check, check_all};

fn run(source: &str) -> Vec<u8> {
    let program = check(source.as_bytes()).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    program.verify_source(source).unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    output
}

#[test]
fn named_and_nested_records_construct_and_select_fields() {
    let source = "type Hour=int[0..23] => wrap;
        type Clock=struct { hour:Hour; label:string; };
        type Dashboard=struct { clock:Clock; ready:bool; };
        fn main(){
            let board:Dashboard={ready:true,clock:{label:\"海\",hour:24}};
            print(board.clock.hour,board.clock.label,board.ready);
        }";
    assert_eq!(run(source), "0 海 true\n".as_bytes());
}

#[test]
fn records_survive_calls_branches_and_early_returns() {
    let source = "type Pair=struct { first:int; second:int; };
        fn choose(p:Pair, test:bool)->Pair {
            if(test){return p;}
            return {second:p.first,first:p.second};
        }
        fn main(){
            let p:Pair={first:3,second:7};
            let q:Pair=choose(p,false);
            print(q.first,q.second,choose(p,true).first);
        }";
    assert_eq!(run(source), b"7 3 3\n");
}

#[test]
fn record_field_sets_and_completed_components_are_checked_in_dead_code() {
    for (source, code) in [
        (
            "type R=struct {x:int;y:int;};fn main(){if(false){let r:R={x:1};}}",
            "WrongType",
        ),
        (
            "type R=struct {x:int;};fn main(){let r:R={x:1,z:2};}",
            "WrongType",
        ),
        (
            "type R=struct {x:int;};fn main(){let r:R={x:1,x:2};}",
            "DuplicateBinding",
        ),
        (
            "type A=struct {x:int;};type B=struct {x:int;};fn main(){let a:A={x:1};let b:B=a;}",
            "WrongType",
        ),
    ] {
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|e| e.code == code),
            "{source}: {errors:?}"
        );
    }
}

#[test]
fn uncertain_record_field_rejects_every_unproven_candidate() {
    let source = "type Small=int[0..1];type R=struct {x:Small;};
        fn take(n:int){let r:R={x:n};print(r.x);}
        fn main(){take(0);}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().any(|e| e.code == "MissingEvidence"),
        "{errors:?}"
    );
}

#[test]
fn record_membership_narrows_an_unchanged_value_but_preserves_component_types() {
    let source = "type Small=int[0..1];type Raw=struct{x:int;};type R=struct{x:Small;};
        fn take(n:int){let raw:Raw={x:n};if(raw in R){let narrowed:R={x:raw.x};print(narrowed.x);}}
        fn main(){take(1);take(2);}";
    assert_eq!(run(source), b"1\n");
    let bad = "type Small=int[0..1];type Raw=struct{x:int;};type R=struct{x:Small;};
        fn main(){let raw:Raw={x:1};if(raw in R){let narrowed:R=raw;}}";
    let errors = check_all(bad.as_bytes()).unwrap_err();
    assert!(errors.iter().any(|e| e.code == "WrongType"), "{errors:?}");
}

#[test]
fn nested_records_pass_through_early_returns_and_correct_fields_again() {
    let source = "type Hour=int[0..23]=>wrap;type Clock=struct{hour:Hour;label:string;};
        type Dash=struct{clock:Clock;ready:bool;};
        fn select(p:Dash,b:bool)->Dash{if(b){return p;}
            return {ready:p.ready,clock:{label:p.clock.label,hour:p.clock.hour+24}};}
        fn main(){let p:Dash={ready:true,clock:{label:\"海\",hour:24}};
            let q=select(p,false);print(q.clock.hour,q.clock.label,q.ready);}";
    assert_eq!(run(source), "0 海 true\n".as_bytes());
}

#[test]
fn verifier_rejects_wrong_record_layout_and_field_index() {
    let source = vec![
        Step {
            span: Span(0, 1),
            ty: Some(Type::Int),
            inst: Inst::Const(Value::Int(1.into())),
        },
        Step {
            span: Span(0, 1),
            ty: Some(Type::Record(9)),
            inst: Inst::Record {
                owner: 9,
                fields: vec![0],
                layout: vec![Type::Int],
            },
        },
        Step {
            span: Span(0, 1),
            ty: Some(Type::Int),
            inst: Inst::Field {
                record: 1,
                index: 0,
                layout: vec![Type::Int],
            },
        },
    ];
    let mut p = Program(source);
    assert!(p.verify().is_ok());
    p.0[2].inst = Inst::Field {
        record: 1,
        index: 1,
        layout: vec![Type::Int],
    };
    assert!(p.verify().is_err());
    p.0[2].inst = Inst::Field {
        record: 1,
        index: 0,
        layout: vec![Type::Bool],
    };
    assert!(p.verify().is_err());
    p.0[1].inst = Inst::Record {
        owner: 9,
        fields: vec![0],
        layout: vec![Type::Bool],
    };
    assert!(p.verify().is_err());
}

#[test]
fn record_guard_evidence_expires_after_assignment() {
    let source = "type Small=int[0..1];type Raw=struct{x:int;};type R=struct{x:Small;};
        fn take(n:int){var raw:Raw={x:n};if(raw in R){raw={x:2};let r:R={x:raw.x};}}
        fn main(){take(0);}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().any(|e| e.code == "ConstraintViolation"),
        "{errors:?}"
    );
}

#[test]
fn record_membership_matches_fields_by_name_across_layouts() {
    let source = "type Small=int[0..1];type Raw=struct{label:string;x:int;};
        type R=struct{x:Small;label:string;};
        fn take(n:int){let raw:Raw={x:n,label:\"海\"};
            if(raw in R){let r:R={label:raw.label,x:raw.x};print(r.x,r.label);}}
        fn main(){take(1);take(2);}";
    assert_eq!(run(source), "1 海\n".as_bytes());
}

#[test]
fn record_field_facts_survive_calls_and_short_circuit_branches() {
    let source = "type Small=int[0..1];type Raw=struct{label:string;x:int;};
        type Bounded=struct{x:Small;label:string;};
        fn relay(value:Raw)->Raw{return value;}
        fn inspect(n:int,choose:bool){
            let raw:Raw=relay({label:\"x\",x:n});
            if(choose && raw in Bounded){let x:Small=raw.x;print(x);}
            let matched=raw in Bounded;
            if(matched){let x:Small=raw.x;print(x);}
        }
        fn main(){inspect(1,true);inspect(0,false);inspect(2,true);}";
    assert_eq!(run(source), b"1\n1\n0\n0\n");
}

#[test]
fn record_membership_does_not_narrow_a_fresh_evaluation() {
    let source = "type Small=int[0..1];type Raw=struct{x:int;};
        type Bounded=struct{x:Small;};
        fn make(n:int)->Raw{return {x:n};}
        fn main(){let n=?int[0..2];
            if(make(n) in Bounded){let x:Small=make(n).x;print(x);}}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().any(|error| error.code == "MissingEvidence"),
        "{errors:?}"
    );
}

#[test]
fn simultaneous_record_field_failures_follow_declaration_order() {
    for entries in ["x:2,y:3", "y:3,x:2"] {
        let source = format!(
            "type Small=int[0..1];type R=struct{{x:Small;y:Small;}};
            fn main(){{let r:R={{{entries}}};}}"
        );
        let error = check(source.as_bytes()).unwrap_err();
        assert_eq!(error.code, "ConstraintViolation", "{source}: {error:?}");
        assert_eq!(&source[error.span.0..error.span.1], "2");
    }
}

#[test]
fn record_field_failure_precedes_cross_field_predicate_failure() {
    let source = "type Small=int[0..1];type R=struct{x:Small;y:Small;} where value.x < value.y;
        fn main(){let r:R={x:2,y:1};}";
    let error = check(source.as_bytes()).unwrap_err();
    assert_eq!(error.code, "ConstraintViolation", "{error:?}");
    assert_eq!(&source[error.span.0..error.span.1], "2");
}

#[test]
fn base_does_not_erase_field_type_invariance() {
    for (left, right) in [("int[0..1]", "int[1..2]"), ("int[0..1|2..3]", "int[0..3]")] {
        let source = format!(
            "type A=struct{{x:{left};}};type B=struct{{x:{right};}};
            fn main(){{let a:A={{x:1}};let b:B=base(a);print(b.x);}}"
        );
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert!(errors.iter().any(|e| e.code == "WrongType"), "{errors:?}");
    }
}
