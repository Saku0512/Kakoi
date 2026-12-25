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
