use kakoi_core::{
    Binary64,
    ir::{ArrayType, Leaf, Op, Type, Value},
};
use std::sync::Arc;

fn unique(ty: ArrayType, values: Vec<Value>) -> Value {
    Op::ArrayUnique
        .eval(&[&Value::Array(ty, Arc::from(values))])
        .unwrap()
}

#[test]
fn uniqueness_matches_source_float_and_nested_equality() {
    let float = |x| Value::Float(Binary64::new(x));
    let floats = ArrayType::of(Type::Float);
    assert_eq!(
        unique(floats, vec![float(f64::NAN), float(f64::NAN)]),
        Value::Bool(true)
    );
    assert_eq!(
        unique(floats, vec![float(0.0), float(-0.0)]),
        Value::Bool(false)
    );
    assert_eq!(
        unique(floats, vec![float(1.0), float(2.0)]),
        Value::Bool(true)
    );
    let ints = ArrayType::of(Type::Int);
    let nested = ArrayType {
        leaf: Leaf::Int,
        depth: 2,
    };
    let a = Value::Array(ints, Arc::from(vec![Value::Int(4.into())]));
    assert_eq!(unique(nested, vec![a.clone(), a]), Value::Bool(false));
}
