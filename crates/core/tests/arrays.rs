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
