# From a clock to a checked write

Use the [source installation](compiler.md#install-from-source) and run the commands from the repository root. Start with the [clock](../examples/clock.koi). Its last line of output is `Saku 0` because writing 24 to an `Hour` wraps it to 0.

For the next steps, follow the [guided examples](guide.md) or [日本語版](guide.ja.md) through a die roll, a constrained file identifier and a guarded write.

## Compare the two execution paths

```sh
kakoi check examples/scalars/wrap.koi
kakoi run examples/scalars/wrap.koi --interpret
kakoi run examples/scalars/wrap.koi -O3
```

A successful check is silent. Both runs should print two lines, first `0`, then `23`. The interpreter executes the typed IR. The native command optimizes, links and runs a temporary executable. To compare bytes including line endings, use a temporary directory.

```sh
(
    set -eu
    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    file=examples/scalars/wrap.koi
    kakoi run "$file" --interpret > "$dir/interpreted"
    kakoi run "$file" -O3 > "$dir/native"
    cmp "$dir/interpreted" "$dir/native"
)
```

Each example below has two complete files. The files in `rejected/` deliberately fail with status 1. The adjacent runnable file makes one change. All byte ranges below include the start and exclude the end.

## 1. Wrap in both directions

[Rejected wrap](../examples/scalars/rejected/wrap.koi) · [Runnable wrap](../examples/scalars/wrap.koi)

An unbounded `int` has no first or last value, so `int => wrap` produces `InvalidPolicy` at bytes `20..24`. Replace it with `int[0..23] => wrap`. The interval has 24 values. The first write crosses the upper bound. The second crosses the lower bound. The program prints the stored value after each write.

```text
0
23
```

## 2. Keep a strict upper bound

[Rejected strict write](../examples/scalars/rejected/strict.koi) · [Runnable strict write](../examples/scalars/strict.koi)

```sh
kakoi check examples/scalars/rejected/strict.koi
```

The expected diagnostic points to `percent` at the write.

```text
ConstraintViolation [bytes 55..62]: 'percent' requires int[0..100], got value 101
```

The initializer 99 is valid. Without a wrap policy, adding 2 would store 101. The checker follows the earlier assignment and rejects this write before the program can print anything. Replace `percent += 2` with `percent += 1` to reach the inclusive upper bound.

```sh
kakoi run examples/scalars/strict.koi
```

The corrected program prints the upper bound.

```text
100
```

Use `--diagnostic-format=json` on the rejected check to see the destination, expected range, actual value and byte span separately.

## 3. Convert a named value explicitly

[Rejected conversion](../examples/scalars/rejected/nominal.koi) · [Runnable conversion](../examples/scalars/nominal.koi)

`SourceId` and `TargetId` are distinct types even when both admit 42. Passing a `SourceId` directly into `TargetId(source)` produces `WrongType` at bytes `149..155`. Replace the expression with `TargetId(base(source))`. The inner call exposes the integer. The outer constructor checks it against `1..99`. A source ID of 100 would fail the destination check even with `base`. Here both values fit.

```text
42 42
```

## 4. Calculate beyond 64 bits

[Rejected division](../examples/scalars/rejected/big-int.koi) · [Runnable big integers](../examples/scalars/big-int.koi)

The starting integer is 2 raised to the 64th power. The rejected example produces `ZeroDivisor` at bytes `77..78` because the divisor is zero. The size of the dividend is valid. Replace `n / 0` with `n / 2`. Addition, multiplication and division give this exact line.

```text
18446744073709551617 36893488147419103232 9223372036854775808
```

The compiler has [work limits](compiler.md#results-and-limits) on very large computations.

## 5. Count Unicode scalar values

[Rejected length](../examples/scalars/rejected/unicode.koi) · [Runnable Unicode](../examples/scalars/unicode.koi)

`海🐚` has two Unicode scalar values and seven UTF-8 bytes. The second string uses `e` followed by the combining acute accent `\u{301}`. It can look like a single letter but contains two scalars. Declaring `accent: string[len:1]` produces `ConstraintViolation` at bytes `62..68`. Change the declaration to `accent: string[len:2]`. A precomposed `é` would count as one scalar. The output preserves the two-scalar spelling.

```text
海🐚 é
```

## Scope

These five pairs isolate scalar writes and expressions in language v0.3.0. The v0.5.0 compiler also supports nested conditionals, short-circuit logic, [finite domain loops](compiler.md#finite-integer-loops), [single integer and Boolean draws](compiler.md#single-draws), [functions with explicit returns](../examples/sum.koi), records, simple enums, arrays, fixed-width integers, exact rationals, binary64, open and strided ranges, directional corrections, character domains, bounded string patterns and pure terminating `where` predicates. Finite counted, composite and weighted draws, random replacement and exact odds are supported within the documented limits; payload enums and lifetime values remain unsupported. A valid unsupported feature gives status 3. A compiler resource limit gives status 4. See the [supported source](compiler.md#supported-source), [reservation example](../examples/reservation.koi), [prorated charge](../examples/prorated-charge.koi), [booking batch](../examples/booking-batch.koi) and [conformance tests](../tests/conformance.py).
