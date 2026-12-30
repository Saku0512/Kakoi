//! Direct predicate-cache scaling. Compile with `--cfg execution_scope` for
//! revisions providing the execution-scoped cache; omit it for the baseline.
use kakoi_core::ir::{Op, Value};
use std::{hint::black_box, time::Instant};

fn main() {
    for count in [8, 9, 16] {
        #[cfg(execution_scope)]
        let _scope = kakoi_core::ir::predicate_scope(count);
        let patterns: Vec<_> = (0..count)
            .map(|n| Value::String(format!("a{{500}}x{n}").into()))
            .collect();
        let input = Value::String("abcx0".into());
        let start = Instant::now();
        for i in 0..20_000 {
            assert_eq!(
                black_box(
                    Op::PatternMatches.eval(&[black_box(&input), black_box(&patterns[i % count])])
                ),
                Ok(Value::Bool(false))
            );
        }
        println!(
            "patterns_{count}_20000_ms={:.3}",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}
