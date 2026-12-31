use kakoi_core::check_all;
use kakoi_core::ir::{ArrayType, Inst, Leaf, Op, Type, Value};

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
        fn main(){let grid:array<Row>=rows();print(grid[0],select(grid[1],0),select([7,8],1),Row([]));}";
    assert_eq!(run(source), b"[] 0 8 []\n");
}

#[test]
fn nested_record_and_array_updates_rebuild_the_root() {
    let source = "type Hour is int[0..23]=>wrap;
        type Clock is struct{hour:Hour;label:string;};
        type Row is array<Clock>;
        type Dashboard is struct{rows:array<Row>;ready:bool;};
        fn main(){
            let mut board:Dashboard={ready:true,rows:[
                [{hour:1,label:\"a\"},{hour:2,label:\"b\"}],
                [{hour:3,label:\"c\"}]
            ]};
            board.rows[0][1].hour=26;
            board.rows[1][0].label=\"z\";
            print(board.rows[0][0].hour,board.rows[0][1].hour,
                board.rows[0][1].label,board.rows[1][0].label,board.ready);
        }";
    assert_eq!(run(source), b"1 2 b z true\n");
}

#[test]
fn nested_updates_accept_dynamic_indices_and_compound_assignment() {
    let source = "type Cell is struct{value:int;};
        fn update(cells:array<Cell>,i:int[0..1])->array<Cell>{
            let mut result:array<Cell>=cells;result[i].value+=5;return result;
        }
        fn main(){let cells:array<Cell>=update([{value:1},{value:2}],1);print(cells[0].value,cells[1].value);}";
    assert_eq!(run(source), b"1 7\n");
}

#[test]
fn nested_updates_report_invalid_destinations() {
    for (source, code) in [
        (
            "fn main(){let value:struct{x:int;}={x:1};value.x=2;}",
            "NotMutable",
        ),
        (
            "fn main(){let mut value:struct{x:int;}={x:1};value.y=2;}",
            "UnknownName",
        ),
        (
            "fn main(){let mut value:int=1;value.x=2;}",
            "InvalidOperation",
        ),
        (
            "fn main(){let mut value:int=1;value[0]=2;}",
            "InvalidOperation",
        ),
        (
            "fn main(){let mut value:array<int>=[1];value[true]=2;}",
            "WrongType",
        ),
        (
            "fn main(){let mut value:array<int>=[1];value[0]=false;}",
            "WrongType",
        ),
    ] {
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|error| error.code == code),
            "{source}: expected {code}, got {errors:?}"
        );
    }
}

#[test]
fn nested_updates_reject_invalid_indices_and_enclosing_constraints() {
    for (source, fragment) in [
        (
            "type Rooms is array<int>[len:3,sorted:asc,unique:true];
             fn main(){let mut rooms:Rooms=[1,2,3];rooms[1]=3;}",
            "rooms",
        ),
        (
            "type Booking is struct{start:int;end:int;} where value.start<value.end;
             type Batch is array<Booking>[len:2];
             fn main(){let mut batch:Batch=[{start:1,end:3},{start:4,end:6}];
                 batch[0].end=0;}",
            "batch",
        ),
        (
            "type Booking is struct{start:int;end:int;};
             fn main(){let mut batch:array<Booking>=[{start:1,end:3}];batch[1].end=4;}",
            "[",
        ),
    ] {
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.code == "ConstraintViolation"),
            "{source}: {errors:?}"
        );
        let primary = &errors[0];
        assert_eq!(
            &source[primary.span.0..primary.span.1],
            fragment,
            "{errors:?}"
        );
    }
}

#[test]
fn dynamic_nested_updates_cannot_bypass_enclosing_predicates() {
    let source = "type Booking is struct{start:int;end:int;} where value.start<value.end;
        fn adjust(booking:Booking,end:int)->Booking{
            let mut result:Booking=booking;result.end=end;return result;
        }
        fn main(){let booking:Booking={start:1,end:3};print(adjust(booking,0).end);}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().any(|error| error.code == "MissingEvidence"),
        "{errors:?}"
    );
}

#[test]
fn dynamic_nested_updates_cannot_bypass_leaf_domains() {
    let source = "type Hour is int[0..23];
        type Clock is struct{hour:Hour;};
        fn set(clock:Clock,hour:int)->Clock{
            let mut result:Clock=clock;result.hour=hour;return result;
        }
        fn main(){let clock:Clock={hour:1};print(set(clock,99).hour);}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| matches!(error.code, "ConstraintViolation" | "MissingEvidence")),
        "{errors:?}"
    );
}

#[test]
fn dynamic_nested_updates_reject_provably_negative_indices() {
    let source = "fn set(values:array<int>,index:int[-1])->array<int>{
            let mut result:array<int>=values;result[index]=0;return result;
        }
        fn main(){print(set([1],-1));}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.code == "ConstraintViolation"),
        "{errors:?}"
    );
}

#[test]
fn array_replacement_is_atomic_at_the_kir_boundary() {
    let ty = ArrayType {
        leaf: Leaf::Int,
        depth: 1,
    };
    let original = Value::Array(ty, vec![Value::Int(1.into()), Value::Int(2.into())].into());
    let invalid_index = Value::Int(2.into());
    let replacement = Value::Int(9.into());
    assert_eq!(
        Op::ArraySet.eval(&[&original, &invalid_index, &replacement]),
        Err("IndexOutOfBounds")
    );
    assert_eq!(original.to_string(), "[1, 2]");

    let valid_index = Value::Int(0.into());
    let updated = Op::ArraySet
        .eval(&[&original, &valid_index, &replacement])
        .unwrap();
    assert_eq!(updated.to_string(), "[9, 2]");
    assert_eq!(original.to_string(), "[1, 2]");
}

#[test]
fn rejected_reservation_update_and_kir_replacement_preserve_the_prior_batch() {
    let source = include_str!("../../../examples/rejected/booking-batch-invariant.koi");
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert_eq!(errors[0].code, "ConstraintViolation", "{errors:?}");
    assert_eq!(&source[errors[0].span.0..errors[0].span.1], "batch");

    let record = |room: i32, user: i32, guest: &str, start: i32, end: i32| {
        Value::Record(
            0,
            vec![
                Value::Int(room.into()),
                Value::Int(user.into()),
                Value::String(guest.into()),
                Value::Int(start.into()),
                Value::Int(end.into()),
            ]
            .into(),
        )
    };
    let ty = ArrayType {
        leaf: Leaf::Record(0),
        depth: 1,
    };
    let original = Value::Array(
        ty,
        vec![
            record(101, 7, "Saku", 540, 600),
            record(205, 8, "Mina", 600, 660),
            record(410, 9, "Alex", 720, 780),
        ]
        .into(),
    );
    let prior = original.clone();
    let invalid_index = Value::Int(3.into());
    let replacement = record(999, 99, "Other", 0, 1);
    assert_eq!(
        Op::ArraySet.eval(&[&original, &invalid_index, &replacement]),
        Err("IndexOutOfBounds")
    );
    assert_eq!(original, prior);
}

#[test]
fn declared_arrays_keep_their_element_type_across_replacement() {
    assert_eq!(
        run("fn main(){let mut a:array<int>=[1,2];a=[];a=[7];print(a[0]);}"),
        b"7\n"
    );
    assert_eq!(
        run("fn main(){let a:array<array<int>>=[[1],[2,3]];print(a[1][1]);}"),
        b"3\n"
    );
}

#[test]
fn dynamic_index_keeps_the_union_of_possible_elements() {
    assert_eq!(
        run(
            "fn f(i:int){let xs:array<int>=[1,2];let n:int[1..2]=xs[i];print(n);} fn main(){f(1);}"
        ),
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
    let src = "fn f(i:int[-1..1]) {let xs:array<array<int>>=[[1],[2,3]];
        let n:int[1..2]=xs[i][0];let m:int[3]=xs[i][1];print(n,m);}
        fn main(){f(1);}";
    assert_eq!(run(src), b"2 3\n");
    let src =
        "fn f(i:int){let xs:array<struct{x:int;}>=[{x:1},{x:2}];let n:int[1..2]=xs[i].x;print(n);}
        fn main(){f(1);}";
    assert_eq!(run(src), b"2\n");
}

#[test]
fn anonymous_record_arrays_share_layouts_across_calls() {
    let src = "fn make()->array<struct{b:int;a:bool;}>{return [{a:true,b:7}];}
        fn take(xs:array<struct{a:bool;b:int;}>){print(xs[0].b,xs[0].a);}
        fn main(){take(make());let nested:array<array<struct{a:bool;b:int;}>>=[[{b:1,a:false}],[{a:true,b:2}]];
        take(nested[0]);take(nested[1]);}";
    assert_eq!(run(src), b"7 true\n1 false\n2 true\n");
    let src = "type S is int[0..1];type R is struct{z:S;a:S;};
        fn main(){let xs:array<R>=[{a:2,z:3}];}";
    let error = kakoi_core::check(src.as_bytes()).unwrap_err();
    // Equal-phase diagnostics select the earlier source occurrence, even
    // when the fields were declared in a different order.
    assert_eq!(&src[error.span.0..error.span.1], "2");
}

#[test]
fn check_each_element_in_an_uncalled_function() {
    let src = "fn f(){let x:array<int>=[1/0,2/0];}fn main(){}";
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
    let mut ir = check_all(b"fn main(){let xs:array<int>=[1];print(xs[0]);}").unwrap();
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
            "fn main(){let x:array<int>=[?int[0..1]];print(x[1]);}",
            "ConstraintViolation",
        ),
        ("fn main(){let a:int=[];}", "WrongType"),
        ("fn main(){let a:array<int>=[1,false];}", "WrongType"),
        ("fn main(){let a:array<bool>=[1];}", "WrongType"),
        (
            "type I is int;fn main(){let x:array<int>=[];let y:array<I>=x;}",
            "WrongType",
        ),
        ("type I is int;fn main(){print([1][I(0)]);}", "WrongType"),
        ("fn main(){print([1][false]);}", "WrongType"),
        ("fn main(){print([1][-1]);}", "ConstraintViolation"),
        (
            "fn main(){let x:array<int>=[1,2];print(x[2]);}",
            "ConstraintViolation",
        ),
        (
            "fn main(){let xs:array<int>=[];print(xs[0]);}",
            "ConstraintViolation",
        ),
        (
            "fn main(){print([1][999999999999999999999999]);}",
            "ConstraintViolation",
        ),
    ] {
        let errors = check_all(source.as_bytes()).expect_err(source);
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
            let r:array<rational>=[rational(1)/rational(3),rational(2)];print(r[0],r[0]<r[1]);
            let f:array<float>=[1.0,2.5];print(f[1]);
        }";
    assert_eq!(run(source), b"2\n[255, -1]\n[1, -2]\n1/3 true\n2.5\n");
    let invalid = "fn main(){let xs:array<u8>=[u8(1)];let mut n:u8=xs[0];n=256;}";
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
fn array_membership_checks_every_element_without_correcting_it() {
    let source = "type Small is int[0..1]=>clamp;
        type Row is array<Small>;
        fn main(){
            let empty:array<int>=[];
            print([2] in Row,[0,1] in Row,empty in Row);
            print([[0],[2]] in array<Row>,[[0],[1]] in array<Row>);
        }";
    assert_eq!(run(source), b"false true true\nfalse true\n");
}

#[test]
fn dynamic_array_membership_checks_elements_and_outer_rules() {
    let source = "type Small is int[0..1];
        type Row is array<Small>[len:1..2,unique:true];
        fn inspect(raw:array<int>){print(raw in Row);}
        fn main(){inspect([2]);inspect([0,1]);inspect([1,1]);inspect([]);}";
    assert_eq!(run(source), b"false\ntrue\nfalse\nfalse\n");

    let nested = "type Small is int[0..1];type Row is array<Small>;
        fn inspect(raw:array<array<int>>){print(raw in array<Row>);}
        fn main(){inspect([[0],[2]]);inspect([[0],[1]]);inspect([]);}";
    assert_eq!(run(nested), b"false\ntrue\ntrue\n");

    let pattern = "type Word is string[pattern:/^[A-Z]+$/];
        type Words is array<Word>;
        fn inspect(raw:array<string>){print(raw in Words);}
        fn main(){inspect([\"OK\"]);inspect([\"no\"]);inspect([]);}";
    assert_eq!(run(pattern), b"true\nfalse\ntrue\n");

    let flow = "type Small is int[0..1];type Row is array<Small>[len:1];
        fn inspect(raw:array<int>){
            let mut value:array<int>=raw;
            print(value in Row);
            value=[0];print(value in Row);
        }
        fn main(){inspect([2]);}";
    assert_eq!(run(flow), b"false\ntrue\n");

    let branching = "type Small is int[0..1];type Row is array<Small>;
        fn main(){let mut raw:array<int>=[2];
            if(raw in Row){print(1);}else{print(0);}
            raw=[1];if(raw in Row){print(1);}
        }";
    assert_eq!(run(branching), b"0\n1\n");

    let symbolic = "type Small is int[0..1];type Row is array<Small>;
        fn inspect(flag:bool){let mut raw:array<int>=[2];
            if(flag){raw=[0,1];}print(raw in Row);}
        fn main(){inspect(false);inspect(true);}";
    assert_eq!(run(symbolic), b"false\ntrue\n");

    let carried = "type Small is int[0..1];type Row is array<Small>;
        fn main(){let mut raw:array<int>=[0];
            for(i in int[0..1]){if(i==1){raw=[0,2];}
                if(raw in Row){print(1);}else{print(0);}}
        }";
    assert_eq!(run(carried), b"1\n0\n");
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
