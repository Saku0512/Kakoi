use kakoi_core::check;

fn run(source: &str, expected: &str) {
    let program = check(source.as_bytes()).unwrap_or_else(|e| panic!("{e:?}"));
    program.verify_source(source).unwrap();
    let mut out = Vec::new();
    program.interpret(&mut out).unwrap();
    assert_eq!(out, expected.as_bytes());
}

#[test]
fn pattern_membership_and_guarded_writes() {
    run(
        r#"type S is string[len:1..3,pattern:/(a|ab)b/];
        fn valid(s:string)->bool{return s in S;}
        fn guarded(s:string){if(s in S){let x:S=s;print(x);}}
        fn main(){print(valid("ab"),valid("abb"),valid("a"),valid("xabb"));guarded("abb");}"#,
        "true true false false\nabb\n",
    );
    run(
        r#"fn main(){print("a/b" in string[pattern:/a\/b/],"a\nb" in string[pattern:/a.b/]);}"#,
        "true true\n",
    );
}

#[test]
fn patterns_follow_condition_order_and_limits_are_incomplete() {
    run(
        r#"type S is string[len:0,pattern:/a{999999999999999999999}/];
        fn value()->string{return "x";}
        fn main(){print(value() in S);}"#,
        "false\n",
    );
    run(
        r#"type S is string[bytes:1,pattern:/a{999999999999999999999}/];
        fn valid(s:string)->bool{return s in S;}
        fn main(){print(valid("xx"));}"#,
        "false\n",
    );
    let src = r#"type S is string[pattern:/a{999999999999999999999}/];fn main(){let x:S="a";}"#;
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
    let earlier =
        r#"type S is string[bytes:1,pattern:/a{999999999999999999999}/];fn main(){let x:S="xx";}"#;
    assert_eq!(
        check(earlier.as_bytes()).unwrap_err().code,
        "ConstraintViolation"
    );
    run(
        r#"type S is string[bytes:1,pattern:/a{999999999999999999999}/];fn main(){print("xx" in S);}"#,
        "false\n",
    );
}

#[test]
fn record_membership_short_circuits_before_later_pattern() {
    run(
        r#"type S is string[pattern:/a{999999999999999999999}/];
        type R is struct {a:int[0];z:S;};
        fn valid(a:int,z:string)->bool{return {a:a,z:z} in R;}
        fn main(){print(valid(1,"a"));}"#,
        "false\n",
    );
}
