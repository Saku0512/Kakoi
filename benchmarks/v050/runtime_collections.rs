use kakoi_core::{
    BigInt,
    integer_set::IntegerSet,
    ir::{ArrayType, Op, Type, Value},
    sampling::{Choices, Population},
};
use std::{hint::black_box, sync::Arc, time::Instant};
fn main() {
    for size in [1000, 2000, 4000] {
        let array = Value::Array(
            ArrayType::of(Type::Int),
            (0..size)
                .map(|i| Value::Int(BigInt::from(i)))
                .collect::<Vec<_>>()
                .into(),
        );
        let start = Instant::now();
        for _ in 0..3 {
            assert_eq!(
                black_box(Op::ArrayUnique.eval(&[black_box(&array)])),
                Ok(Value::Bool(true))
            );
        }
        println!(
            "unique_{size}_ms={:.3}",
            start.elapsed().as_secs_f64() * 1000.0 / 3.0
        );
    }
    let input = Value::String(Arc::from("abc猫"));
    let chars = Value::String(Arc::from("0;97,122;29483,29483"));
    let pattern = Value::String(Arc::from("[a-z]+猫"));
    for (name, op, desc) in [
        ("chars", Op::CharsIn, chars),
        ("pattern", Op::PatternMatches, pattern),
    ] {
        let start = Instant::now();
        for _ in 0..20000 {
            assert_eq!(
                black_box(op.eval(&[black_box(&input), black_box(&desc)])),
                Ok(Value::Bool(true))
            );
        }
        println!(
            "{name}_20000_ms={:.3}",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    for size in [128, 512, 2048] {
        let set = IntegerSet::from_intervals(
            (0..size)
                .map(|n| (BigInt::from(n * 3), BigInt::from(n * 3)))
                .collect(),
        );
        let start = Instant::now();
        for i in 0..20000 {
            let n = i % size;
            assert_eq!(
                black_box(set.select(&BigInt::from(n))).unwrap(),
                BigInt::from(n * 3)
            );
        }
        println!(
            "select_{size}_20000_ms={:.3}",
            start.elapsed().as_secs_f64() * 1000.0
        );
        let population = Population::Int(Arc::new(set));
        let mut choices = Choices::from_ranks((0..20000).map(|i| BigInt::from(i % size)));
        let start = Instant::now();
        for i in 0..20000 {
            assert_eq!(
                black_box(choices.draw(&population)).unwrap(),
                Value::Int(BigInt::from((i % size) * 3))
            );
        }
        println!(
            "draw_{size}_20000_ms={:.3}",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}
