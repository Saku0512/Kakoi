use kakoi_core::{check_all, validate_declarations};

fn codes(source: &str) -> Vec<&'static str> {
    check_all(source.as_bytes())
        .unwrap_err()
        .into_iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn predicate_uses_candidate_type_and_requires_boolean_result() {
    assert_eq!(codes("type T=int where value+1;fn main(){}"), ["WrongType"]);
    assert_eq!(
        codes("type T=int where value < missing;fn main(){}"),
        ["UnknownName"]
    );
    assert_eq!(
        codes("type T=int where value in Absent;fn main(){}"),
        ["UnknownType"]
    );
    assert_eq!(
        codes("type T=int where value < 10;fn main(){}"),
        ["UnsupportedCore"]
    );
    assert_eq!(
        codes("type T=struct{a:int;b:int;} where { value.a < value.b };fn main(){}"),
        ["UnsupportedCore"]
    );
}

#[test]
fn predicate_validation_resolves_forward_helpers_in_both_modes() {
    let source = "type T=int where allowed(value);fn allowed(x:int)->bool{return x>0;}fn main(){}";
    assert_eq!(codes(source), ["UnsupportedCore"]);
    let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["UnsupportedCore"]
    );
}

#[test]
fn pure_context_rejects_reachable_effects_and_dependency_cycles() {
    for source in [
        "type T=int where ?bool;fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{print(x);return true;}fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{return helper(x);}fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{var y=x;y=1;return true;}fn main(){}",
        "type T=int where value in T;fn main(){}",
        "type T=char where \"a\" in string[chars:T];fn main(){}",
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
fn statically_skipped_effects_do_not_create_validation_dependencies() {
    for source in [
        "type T=int where false && ?bool;fn main(){}",
        "type T=int where true || (value in T);fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{if(false){print(x);}return true;}fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{return true;helper(x);}fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{for(i in int[1..0]){print(i);}return true;}fn main(){}",
        "type T=int[0] where helper(value);fn helper(x:int[0])->bool{if(x!=0){print(x);}return true;}fn main(){}",
        "type T=int where helper(value);fn helper(x:int)->bool{if(x==1){return true;}print(x);return true;}fn main(){}",
    ] {
        assert_eq!(codes(source), ["UnsupportedCore"], "{source}");
    }
}

#[test]
fn indirect_helper_cycle_reports_the_dependency_path() {
    let source = "type T=int where first(value);fn first(x:int)->bool{return second(x);}fn second(x:int)->bool{return first(x);}fn main(){}";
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
    let source = "type T=int where helper(value);fn helper(x:int)->bool{let z=1/0;print(x);return true;}fn main(){}";
    assert_eq!(codes(source), ["ZeroDivisor"]);
}
