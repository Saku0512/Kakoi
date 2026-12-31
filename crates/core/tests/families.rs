use kakoi_core::{BigInt, Span, check, sampling::Choices};

fn run(source: &str, expected: &str) {
    let program = check(source.as_bytes()).unwrap_or_else(|error| panic!("{source}: {error:?}"));
    program.verify_source(source).unwrap();
    let mut out = Vec::new();
    program.interpret(&mut out).unwrap();
    assert_eq!(out, expected.as_bytes());
}

#[test]
fn family_routes_through_members_without_changing_the_original() {
    run(
        "type Egg is int[0..9]{overflow=>evolve(Chicken);};\
         type Chicken is int[10..99]{underflow=>evolve(Egg);overflow=>evolve(Phoenix);};\
         type Phoenix is int[100..999]{underflow=>evolve(Chicken);overflow=>clamp;};\
         family Pet is Egg|Chicken|Phoenix;\
         fn main(){let mut pet:Pet=Egg(0);pet+=15;print(typeof(pet));\
         pet+=100;print(typeof(pet));pet-=110;print(typeof(pet),pet);}",
        "Chicken\nPhoenix\nEgg 5\n",
    );
    run(
        "type Egg is int[0..9]{overflow=>evolve(Chicken);};\
         type Chicken is int[10..99]{underflow=>evolve(Egg);overflow=>evolve(Phoenix);};\
         type Phoenix is int[100..999]{underflow=>evolve(Chicken);overflow=>clamp;};\
         family Pet is Egg|Chicken|Phoenix;\
         fn main(){let mut pet:Pet=Egg(0);pet+=1000;print(typeof(pet),pet);}",
        "Phoenix 999\n",
    );
}

#[test]
fn invalid_family_declarations_are_rejected() {
    for source in [
        "type A is int[0..2]{overflow=>evolve(B);};type B is int[2..3];family F is A|B;fn main(){}",
        "type A is int[0]{overflow=>evolve(B);};type B is bool;family F is A|B;fn main(){}",
        "type A is int[0]{overflow=>evolve(C);};type B is int[1];family F is A|B;fn main(){}",
        "type A is int[0] where false {overflow=>evolve(B);};type B is int[1];family F is A|B;fn main(){}",
        "type A is int[0..9];type B is int[10..19]{underflow=>evolve(A);};family F is A|B;fn main(){let mut f:F=A(0);f+=15;}",
    ] {
        assert!(check(source.as_bytes()).is_err(), "{source}");
    }
}

#[test]
fn drawn_candidates_route_from_the_original_member() {
    let source = "type Egg is int[0..9]{overflow=>evolve(Chicken);};\
        type Chicken is int[10..99]{underflow=>evolve(Egg);overflow=>evolve(Phoenix);};\
        type Phoenix is int[100..999]{underflow=>evolve(Chicken);overflow=>clamp;};\
        family Pet is Egg|Chicken|Phoenix;\
        fn main(){let mut pet:Pet=Egg(0);let n:int=?int[15|1000];\
        pet+=n;print(typeof(pet),pet);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "Chicken 15\n"), (1, "Phoenix 999\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn family_origin_survives_a_typed_function_call() {
    let source = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};\
        family F is A|B;\
        fn step(x:F,n:int[10|30])->F{return x+n;}\
        fn main(){let x:F=A(0);let n:int[10|30]=?int[10|30];\
        let y:F=step(x,n);print(typeof(y),y,typeof(x),x);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "B 10 A 0\n"), (1, "B 19 A 0\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn function_family_boundaries_prove_unnamed_values() {
    let declarations = "type A is int[0]{overflow=>evolve(B);};\
        type B is int[1]{underflow=>evolve(A);};family F is A|B;";
    for function in [
        "fn bad(x:int)->F{return x;}",
        "fn bad(x:int)->F{let y:F=x;return y;}",
        "fn bad(x:int)->F{return base(x);}",
    ] {
        let source = format!("{declarations}{function}fn main(){{}}");
        assert!(check(source.as_bytes()).is_err(), "{source}");
        assert!(
            kakoi_core::validate_declarations(source.as_bytes()).is_err(),
            "{source}"
        );
    }
    run(
        &format!(
            "{declarations}fn make(x:int[0..1])->F{{return x;}}\
             fn main(){{let x:int[0..1]=1;let y:F=make(x);print(typeof(y),y);}}"
        ),
        "B 1\n",
    );
    let predicate = "type Even is int[0..2] where value%2==0 {overflow=>evolve(Three);};\
        type Three is int[3]{underflow=>evolve(Even);};family G is Even|Three;";
    run(
        &format!(
            "{predicate}fn make(x:int[0])->G{{return x;}}\
             fn main(){{let x:int[0]=0;let y:G=make(x);print(typeof(y),y);}}"
        ),
        "Even 0\n",
    );
    let invalid = format!("{predicate}fn bad(x:int[1])->G{{return x;}}fn main(){{}}");
    assert!(check(invalid.as_bytes()).is_err());
}

#[test]
fn dynamic_family_routes_prove_final_predicates() {
    let declaration = "type A is int[0]{overflow=>evolve(B);};\
        type B is int[1]{underflow=>evolve(A);};";
    let body = "fn main(){let mut x:F=A(0);x+=?int[0|1];print(typeof(x),x);}";
    let source = format!("{declaration}family F is A|B where value>=0;{body}");
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "A 0\n"), (1, "B 1\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
    let invalid = format!("{declaration}family F is A|B where value==0;{body}");
    assert!(check(invalid.as_bytes()).is_err());

    let predicate_member = "type A is int[0..2] where value%2==0 {overflow=>evolve(B);};\
        type B is int[3]{underflow=>evolve(A);};family F is A|B;\
        fn main(){let mut x:F=A(0);x+=?int[0|2];print(typeof(x),x);}";
    let program = check(predicate_member.as_bytes()).unwrap();
    for (rank, expected) in [(0, "A 0\n"), (1, "A 2\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn irregular_member_builtin_corrections_require_membership() {
    let declaration = "type A is int[0..4 step 2]{overflow=>wrap;underflow=>evolve(B);};\
        type B is int[5]{underflow=>evolve(A);};family F is A|B;";
    run(
        &format!("{declaration}fn main(){{let mut x:F=A(0);x+=?int[5];print(typeof(x),x);}}"),
        "A 0\n",
    );
    let invalid = format!("{declaration}fn main(){{let mut x:F=A(0);x+=?int[6];}}");
    assert!(check(invalid.as_bytes()).is_err());
}

#[test]
fn function_family_updates_route_and_report_the_destination() {
    let family = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};\
        family F is A|B;";
    run(
        &format!(
            "{family}fn grow()->F{{let mut x:F=A(0);x+=30;return x;}}\
             fn main(){{let x:F=grow();print(typeof(x),x);}}"
        ),
        "B 19\n",
    );
    run(
        &format!(
            "{family}fn grow()->F{{let mut x:F=A(0);x=30;return x;}}\
             fn main(){{let x:F=grow();print(typeof(x),x);}}"
        ),
        "B 19\n",
    );
    run(
        &format!(
            "{family}type Box is struct{{item:F;}};\
             fn grow()->Box{{let mut box:Box={{item:A(0)}};box.item+=30;return box;}}\
             fn main(){{let x:Box=grow();print(typeof(x.item),x.item);}}"
        ),
        "B 19\n",
    );
    let strict = "type A is int[0..9]{overflow=>strict;underflow=>evolve(B);};\
        type B is int[10..19]{underflow=>evolve(A);};family F is A|B;";
    let source = format!("{strict}fn main(){{let mut x:F=A(0);x+=30;}}");
    let error = check(source.as_bytes()).unwrap_err();
    let at = source.rfind("x+=30").unwrap();
    assert_eq!(error.code, "ConstraintViolation");
    assert_eq!(error.span, Span(at, at + 1));
    let uncalled = format!("{strict}fn bad()->F{{let mut x:F=A(0);x+=30;return x;}}fn main(){{}}");
    assert!(check(uncalled.as_bytes()).is_err());
    assert!(kakoi_core::validate_declarations(uncalled.as_bytes()).is_err());
    let nested = format!(
        "{strict}type Box is struct{{item:F;}};\
         fn bad()->Box{{let mut box:Box={{item:A(0)}};box.item+=30;return box;}}fn main(){{}}"
    );
    assert!(check(nested.as_bytes()).is_err());
    assert!(kakoi_core::validate_declarations(nested.as_bytes()).is_err());
    let fragment = format!("{family}fn identity(x:F)->F{{return x;}}");
    assert!(kakoi_core::validate_declarations(fragment.as_bytes()).is_ok());
}

#[test]
fn two_reads_of_the_same_family_value_share_an_origin() {
    run(
        "type A is int[0..9]{overflow=>evolve(B);};\
         type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};\
         family F is A|B;fn twice(x:F)->F{return x+x;}\
         fn main(){let x:F=A(5);let y:F=twice(x);print(typeof(y),y);}",
        "B 10\n",
    );
}

#[test]
fn explicit_parameter_return_and_component_destinations_inject_members() {
    run(
        "type A is int[0..9]{overflow=>evolve(B);};\
         type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};\
         family F is A|B;type Box is struct{item:F;};\
         fn identity(x:F)->F{return x;}\
         fn make()->F{return A(9)+1;}\
         fn main(){let x:F=identity(A(9)+1);let y:F=make();\
         let box:Box={item:A(9)+1};print(typeof(x),typeof(y),typeof(box.item));}",
        "B B B\n",
    );
}

#[test]
fn pending_member_arithmetic_enters_an_explicit_family() {
    run(
        "type Egg is int[0..9]{overflow=>evolve(Chicken);};\
         type Chicken is int[10..99]{underflow=>evolve(Egg);};\
         family Pet is Egg|Chicken;\
         fn main(){let p:Pet=Egg(9)+1;let q:Pet=Pet(Egg(9)+1);\
         print(typeof(p),p,typeof(q),q);}",
        "Chicken 10 Chicken 10\n",
    );
    let source = "type Egg is int[0..9]{overflow=>evolve(Chicken);};\
        type Chicken is int[10..99]{underflow=>evolve(Egg);};\
        family Pet is Egg|Chicken;fn main(){let p:Egg=Egg(9)+1;}";
    assert!(check(source.as_bytes()).is_err());
    let refinement = "type Egg is int[0..9]{overflow=>evolve(Chicken);};\
        type Chicken is int[10..19]{underflow=>evolve(Egg);};\
        family Pet is Egg|Chicken;type Young is Pet[0..9];";
    run(
        &format!("{refinement}fn main(){{let y:Young=Egg(9);print(typeof(y),y);}}"),
        "Egg 9\n",
    );
    let unsafe_update = format!("{refinement}fn main(){{let mut y:Young=Egg(9);y+=1;}}");
    assert!(check(unsafe_update.as_bytes()).is_err());
    let invalid_policy = format!("{refinement}type More is Young=>clamp;fn main(){{}}");
    assert!(check(invalid_policy.as_bytes()).is_err());
}

#[test]
fn unsafe_dynamic_routes_and_different_origins_are_rejected() {
    let head = "type A is int[0]{overflow=>evolve(B);};\
        type B is int[1]{overflow=>evolve(A);};family F is A|B;";
    for body in [
        "fn main(){let mut a:F=A(0);a+=2;}",
        "fn main(){let mut a:F=A(0);a+=?int[1|2];}",
    ] {
        let source = format!("{head}{body}");
        assert!(check(source.as_bytes()).is_err(), "{source}");
    }
    run(
        &format!("{head}fn main(){{let mut a:F=A(0);a+=?int[1];print(typeof(a),a);}}"),
        "B 1\n",
    );
    let source = format!("{head}fn main(){{let a:F=A(0);let b:F=B(1);let c:F=a+b;}}");
    let error = check(source.as_bytes()).unwrap_err();
    assert_eq!(error.code, "InvalidOrigin");
}

#[test]
fn bounded_generated_routes_match_their_integer_model() {
    for index in 0..64 {
        let egg_max = 1 + index % 11;
        let chicken_max = egg_max + 1 + (index * 7) % 17;
        let candidate = (index * 13) % (chicken_max + 9);
        let (tag, result) = if candidate <= egg_max {
            ("Egg", candidate)
        } else if candidate <= chicken_max {
            ("Chicken", candidate)
        } else {
            ("Chicken", chicken_max)
        };
        let source = format!(
            "type Egg is int[0..{egg_max}]{{overflow=>evolve(Chicken);}};\
             type Chicken is int[{}..{chicken_max}]{{underflow=>evolve(Egg);overflow=>clamp;}};\
             family Pet is Egg|Chicken;\
             fn main(){{let mut pet:Pet=Egg(0);pet+={candidate};print(typeof(pet),pet);}}",
            egg_max + 1
        );
        run(&source, &format!("{tag} {result}\n"));
    }
}

#[test]
fn direct_type_observation_completes_the_pending_route() {
    run(
        "type A is int[0..9]{overflow=>evolve(B);};\
         type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};\
         family F is A|B;fn main(){let x:F=A(5);\
         print(typeof(x+30),base(x+30),typeof(x),x);}",
        "B 35 A 5\n",
    );
    let bad = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};\
        family F is A|B;fn main(){let x:F=A(5);print(typeof(x-10));}";
    assert!(check(bad.as_bytes()).is_err());
}

#[test]
fn dynamic_family_respawn_uses_the_selected_member() {
    let source = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{overflow=>respawn(10);};\
        family F is A|B;fn main(){let mut f:F=A(0);f+=?int[10|30];print(typeof(f),f);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "B 10\n"), (1, "B 10\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn dynamic_custom_action_runs_only_on_its_selected_route() {
    let source = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{overflow=>value/3;};\
        family F is A|B;fn main(){let mut f:F=A(0);f+=?int[10|30];print(typeof(f),f);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "B 10\n"), (1, "B 10\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn dynamic_routes_keep_exact_reachable_candidates() {
    let source = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{underflow=>evolve(A);};\
        family F is A|B;fn main(){let mut f:F=A(0);\
        f+=?int[10|11];print(typeof(f),f);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "B 10\n"), (1, "B 11\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn dynamic_custom_must_prove_every_replacement() {
    let source = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{overflow=>value/2;};\
        family F is A|B;fn main(){let mut f:F=A(0);f+=?int[10|60];}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "MissingEvidence"
    );
}

#[test]
fn disjoint_member_predicates_determine_the_starting_tag() {
    let source = "type A is int[0..4] where value<2 {overflow=>evolve(B);};\
        type B is int[0..4] where value>=2 {underflow=>evolve(A);};\
        family F is A|B;fn main(){let a:F=A(1);let b:F=B(3);\
        print(typeof(a),typeof(b));let mut c:F=B(3);c-=?int[0|1];\
        print(typeof(c),c);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "A B\nB 3\n"), (1, "A B\nB 2\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
    let rejected = source.replace("c-=?int[0|1]", "c-=?int[2]");
    assert_eq!(
        check(rejected.as_bytes()).unwrap_err().code,
        "MissingEvidence"
    );
}

#[test]
fn strided_member_gap_cannot_pass_a_dynamic_route() {
    let source = "type A is int[0..4 step 2];\
        type B is int[5]{underflow=>evolve(A);};family F is A|B;\
        fn main(){let mut f:F=A(0);f+=?int[0|1];print(f);}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "MissingEvidence"
    );
}

#[test]
fn finite_set_member_can_join_a_family() {
    let source = "type P is int[0..1] where value==0;\
        type A is P|int[2];type B is int[3]{underflow=>evolve(A);};\
        family F is A|B;fn main(){let a:F=A(0);let mut b:F=B(3);\
        b-=?int[1|3];print(typeof(a),typeof(b),b);}";
    let program = check(source.as_bytes()).unwrap();
    for (rank, expected) in [(0, "A A 2\n"), (1, "A A 0\n")] {
        let mut out = Vec::new();
        let mut choices = Choices::from_ranks([BigInt::from(rank)]);
        program.interpret_with(&mut out, &mut choices).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn an_integer_envelope_does_not_make_an_empty_member_valid() {
    let source = "type A is int[0..2 step 2]&int[1]{overflow=>evolve(B);};\
        type B is int[2]{underflow=>evolve(A);};family F is A|B;fn main(){}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "InvalidDeclaration"
    );
}

#[test]
fn nested_family_writes_use_the_active_member() {
    let strict = "type A is int[0..9];\
        type B is int[10..19]{underflow=>evolve(A);};family F is A|B;\
        type Box is struct{item:F;};";
    for body in [
        "fn main(){let mut box:Box={item:A(0)};box.item=10;}",
        "fn main(){let mut xs:array<F>=[A(0)];xs[0]=10;}",
    ] {
        assert!(
            check(format!("{strict}{body}").as_bytes()).is_err(),
            "{body}"
        );
    }
    let evolving = "type A is int[0..9]{overflow=>evolve(B);};\
        type B is int[10..19]{underflow=>evolve(A);};family F is A|B;\
        type Box is struct{item:F;};";
    run(
        &format!(
            "{evolving}fn main(){{let mut box:Box={{item:A(0)}};\
            box.item=10;print(typeof(box.item),box.item);}}"
        ),
        "B 10\n",
    );
    run(
        &format!(
            "{evolving}fn main(){{let mut xs:array<F>=[A(0)];\
            xs[0]=10;print(typeof(xs[0]),xs[0]);}}"
        ),
        "B 10\n",
    );
}
