use kakoi_core::check_all;
use kakoi_core::ir::{Inst, Op, Type};

fn run(source: &str) -> Vec<u8> {
    let ir = check_all(source.as_bytes()).unwrap();
    ir.verify_source(source).unwrap();
    let mut output = vec![];
    ir.interpret(&mut output).unwrap();
    output
}

#[test]
fn contextual_arrays_cross_calls_and_preserve_element_writes() {
    let source = "type Hour is int[0..23]=>wrap;
        type Row is array<Hour>;
        fn rows() -> array<Row> {return [[], [24,25]];}
        fn select(xs:Row, i:int)->Hour {return xs[i];}
        fn main(){let grid=rows();print(grid[0],select(grid[1],0),select([7,8],1),Row([]));}";
    assert_eq!(run(source), b"[] 0 8 []\n");
}

#[test]
fn inferred_arrays_keep_their_element_type_across_replacement() {
    assert_eq!(
        run("fn main(){var a=[1,2];a=[];a=[7];print(a[0]);}"),
        b"7\n"
    );
    assert_eq!(run("fn main(){let a=[[1],[2,3]];print(a[1][1]);}"), b"3\n");
}

#[test]
fn dynamic_index_keeps_the_union_of_possible_elements() {
    assert_eq!(
        run("fn f(i:int){let xs=[1,2];let n:int[1..2]=xs[i];print(n);} fn main(){f(1);}"),
        b"2\n"
    );
}

#[test]
fn indexing_uses_negative_domains_and_preserves_nested_alternatives() {
    let src = "fn bad(xs:array<int>,i:int[-2..-1])->int{return xs[i];}fn main(){}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "ConstraintViolation" && e.phase == 7)
    );
    let src = "fn f(i:int[-1..1]) {let xs=[[1],[2,3]];
        let n:int[1..2]=xs[i][0];let m:int[3]=xs[i][1];print(n,m);}
        fn main(){f(1);}";
    assert_eq!(run(src), b"2 3\n");
    let src = "fn f(i:int){let xs=[{x:1},{x:2}];let n:int[1..2]=xs[i].x;print(n);}
        fn main(){f(1);}";
    assert_eq!(run(src), b"2\n");
}

#[test]
fn anonymous_record_arrays_share_layouts_across_calls() {
    let src = "fn make()->array<struct{b:int;a:bool;}>{return [{a:true,b:7}];}
        fn take(xs:array<struct{a:bool;b:int;}>){print(xs[0].b,xs[0].a);}
        fn main(){take(make());let nested=[[{b:1,a:false}],[{a:true,b:2}]];
        take(nested[0]);take(nested[1]);}";
    assert_eq!(run(src), b"7 true\n1 false\n2 true\n");
    let src = "type S is int[0..1];type R is struct{z:S;a:S;};
        fn main(){let xs:array<R>=[{a:2,z:3}];}";
    let error = kakoi_core::check(src.as_bytes()).unwrap_err();
    assert_eq!(&src[error.span.0..error.span.1], "3");
}

#[test]
fn check_each_element_in_an_uncalled_function() {
    let src = "fn f(){let x=[1/0,2/0];}fn main(){}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    let positions: Vec<_> = errors
        .iter()
        .filter(|e| e.code == "ZeroDivisor")
        .map(|e| e.span.0)
        .collect();
    assert_eq!(
        positions,
        src.match_indices('/').map(|(i, _)| i).collect::<Vec<_>>()
    );
}

#[test]
fn array_comparisons_check_element_names_and_capabilities_before_values() {
    for src in [
        "type A is int;type B is int;fn main(){let a:array<A>=[];let b:array<B>=[];print(a==b);}",
        "type A is int;type B is int;fn test(a:array<A>,b:array<B>){print(a!=b);}fn main(){}",
        "type R is struct{x:int;};fn main(){let a:array<R>=[];print(a<a);}",
        "type E is enum{X,Y};fn main(){let a:array<E>=[];print(a<a);}",
    ] {
        assert!(
            check_all(src.as_bytes())
                .unwrap_err()
                .iter()
                .any(|e| e.code == "InvalidOperation")
        );
    }
    assert_eq!(
        run("type A is int;fn main(){let a:array<A>=[1];print(a==[1],a<[2]);}"),
        b"true true\n"
    );
}

#[test]
fn kir_verifies_element_and_index_operand_types() {
    let mut ir = check_all(b"fn main(){let xs=[1];print(xs[0]);}").unwrap();
    let array =
        ir.0.iter()
            .position(|s| matches!(s.inst, Inst::Array { .. }))
            .unwrap();
    let index =
        ir.0.iter()
            .position(|s| matches!(s.inst, Inst::Apply(Op::Index, _)))
            .unwrap();
    ir.0[index].ty = Some(Type::Bool);
    assert!(ir.verify().is_err());
    ir.0[index].ty = Some(Type::Int);
    if let Inst::Apply(_, args) = &mut ir.0[index].inst {
        args.swap(0, 1);
    }
    assert!(ir.verify().is_err());
    if let Inst::Apply(_, args) = &mut ir.0[index].inst {
        args.swap(0, 1);
    }
    if let Inst::Array { elements, .. } = &mut ir.0[array].inst {
        elements.push(array);
    }
    assert!(ir.verify().is_err());
}

#[test]
fn rejects_invalid_elements_positions_and_ambiguous_empty_literals() {
    for (source, code) in [
        (
            "fn main(){let x=[?int[0..1]];print(x[1]);}",
            "ConstraintViolation",
        ),
        ("fn main(){let a=[];}", "WrongType"),
        ("fn main(){let a=[[],[1]];}", "WrongType"),
        ("fn main(){let a=[1,false];}", "WrongType"),
        ("fn main(){let a:array<bool>=[1];}", "WrongType"),
        ("type I is int;fn main(){let x=[I(1),2];}", "WrongType"),
        (
            "type I is int;fn main(){let x:array<int>=[];let y:array<I>=x;}",
            "WrongType",
        ),
        ("type I is int;fn main(){print([1][I(0)]);}", "WrongType"),
        ("fn main(){print([1][false]);}", "WrongType"),
        ("fn main(){print([1][-1]);}", "ConstraintViolation"),
        ("fn main(){let x=[1,2];print(x[2]);}", "ConstraintViolation"),
        (
            "fn main(){let xs:array<int>=[];print(xs[0]);}",
            "ConstraintViolation",
        ),
        (
            "fn main(){print([1][999999999999999999999999]);}",
            "ConstraintViolation",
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
fn arrays_keep_numeric_categories_and_infer_a_common_integer_width() {
    let source = "fn take(xs:array<u8>){print(xs[1]);}
        fn mixed(xs:array<int>){print(xs);}
        fn main(){
            take([u8(1),u8(2)]);
            mixed([u8(255),-1]); mixed([1,i16(-2)]);
            let r=[rational(1)/rational(3),rational(2)];print(r[0],r[0]<r[1]);
            let f=[1.0,2.5];print(f[1]);
        }";
    assert_eq!(run(source), b"2\n[255, -1]\n[1, -2]\n1/3 true\n2.5\n");
    let invalid = "fn main(){let xs=[u8(1)];var n=xs[0];n=256;}";
    assert!(
        check_all(invalid.as_bytes())
            .unwrap_err()
            .iter()
            .any(|e| e.code == "ConstraintViolation")
    );
}

#[test]
fn float_array_comparison_requires_total_elements_and_respects_signed_zero() {
    for expr in ["xs==xs", "xs<xs"] {
        let source = format!("fn main(){{let xs:array<float>=[]; print({expr});}}");
        assert!(
            check_all(source.as_bytes())
                .unwrap_err()
                .iter()
                .any(|e| e.code == "InvalidOperation")
        );
    }
    let source = "type F is float where value==value;
        fn main(){let a:array<F>=[-0.0,-2.0]; let b:array<F>=[0.0,-1.0];
        let c:array<F>=[0.0,-2.0]; print(a<b,a==c,a!=c);}";
    assert_eq!(run(source), b"true true false\n");
}

#[test]
fn array_constraints_validate_length_order_and_uniqueness() {
    let source = "type Rooms is array<int>[len:2..4,sorted:asc,unique:true];
        fn main(){
            print([1,2] in Rooms,[1,1] in Rooms,[2,1] in Rooms,[1] in Rooms);
            let empty:array<int>=[];
            print(empty in array<int>[len:0,sorted:desc,unique:true]);
            print([7] in array<int>[len:1,sorted:desc,unique:true]);
            print([1,1,2] in array<int>[sorted:asc,unique:false]);
        }";
    assert_eq!(run(source), b"true false false false\ntrue\ntrue\ntrue\n");
}

#[test]
fn array_constraints_apply_after_element_correction() {
    let source = "type Hour is int[0..23]=>wrap;
        type Schedule is array<Hour>[len:2,sorted:asc,unique:true];
        fn main(){let ok:Schedule=[0,1];print(ok);let bad:Schedule=[0,24];}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.code == "ConstraintViolation")
    );
}

#[test]
fn named_array_refinements_preserve_inherited_constraints() {
    let source = "type Raw is array<int>[len:2..3];
        type Ordered is Raw[sorted:asc];
        type Distinct is Ordered[unique:true];
        fn main(){
            print([1,2] in Distinct,[1,1] in Distinct,[2,1] in Distinct);
            print([1] in Distinct,[1,2,3,4] in Distinct);
        }";
    assert_eq!(run(source), b"true false false\nfalse false\n");

    for source in [
        "type Raw is array<int>;type Bad is Raw[bytes:2];fn main(){}",
        "type Raw is array<float>;type Bad is Raw[unique:true];fn main(){}",
    ] {
        assert!(
            check_all(source.as_bytes())
                .unwrap_err()
                .iter()
                .any(|error| error.code == "InvalidDeclaration"),
            "{source}"
        );
    }
}

#[test]
fn function_boundaries_require_outer_array_constraint_evidence() {
    let source = "fn take(xs:array<int>[len:2]){print(xs);}
        fn pass(xs:array<int>){take(xs);}
        fn main(){pass([1]);}";
    assert!(
        check_all(source.as_bytes())
            .unwrap_err()
            .iter()
            .any(|error| error.code == "MissingEvidence")
    );

    assert_eq!(
        run("fn take(xs:array<int>[len:2]){print(xs);}
            fn pass(xs:array<int>){if(xs in array<int>[len:2]){take(xs);}}
            fn main(){pass([1]);pass([1,2]);}"),
        b"[1, 2]\n"
    );

    let source = "fn duplicate(x:int){
            let xs:array<int>[unique:true]=[x,x];print(xs);
        }fn main(){duplicate(1);}";
    assert!(
        check_all(source.as_bytes())
            .unwrap_err()
            .iter()
            .any(|error| error.code == "MissingEvidence")
    );

    assert!(
        check_all(
            "fn take(xs:array<int>[len:2]){print(xs);}
         fn pass(xs:array<int>[len:2]){take(xs);}
         fn main(){pass([1,2]);}"
                .as_bytes()
        )
        .is_ok()
    );
}

#[test]
fn array_constraints_require_element_capabilities_at_declaration() {
    for source in [
        "type Bad is array<float>[unique:true];fn main(){}",
        "type F is float where true;type Bad is array<F>[unique:true];fn main(){}",
        "type Person is struct{id:int;};type Bad is array<Person>[sorted:asc];fn main(){}",
        "type Kind is enum{A,B};type Bad is array<Kind>[sorted:desc];fn main(){}",
    ] {
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.code == "InvalidDeclaration"),
            "{source}: {errors:?}"
        );
    }
    assert_eq!(
        run("type Person is struct{id:int;name:string;};
            type Roster is array<Person>[unique:true];
            fn main(){print([{id:1,name:\"a\"}] in Roster,
                [{id:1,name:\"a\"},{name:\"a\",id:1}] in Roster);}"),
        b"true false\n"
    );
    assert_eq!(
        run("type F is float where value==value;
            type Values is array<F>[sorted:asc,unique:true];
            fn main(){print([F(1.0),F(2.0)] in Values);}"),
        b"true\n"
    );
}
