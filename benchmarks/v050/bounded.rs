//! Equivalent nonnegative bounded-policy arithmetic, not arbitrary precision.
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 { std::process::exit(2); }
    let value: u64 = args[1].parse().unwrap();
    let iterations: usize = args[2].parse().unwrap();
    if value > 1_000_000 || iterations == 0 { std::process::exit(2); }
    let mut value = value;
    for _ in 0..iterations {
        let exact = u128::from(value) * 1_664_525 + 1_013_904_223;
        value = (exact % 1_000_001) as u64;
    }
    println!("{value}");
}
