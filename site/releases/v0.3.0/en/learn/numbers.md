# Numbers

## Learning objective {#learning-objective}

Distinguish Kakoi's three numeric categories and predict when a destination—not an intermediate expression—checks width or range.

## Arbitrary and fixed-width integers {#integers}

`int` is arbitrary precision. `i8`, `i16`, `i32`, and `i64` are signed fixed-width integers; `u8`, `u16`, `u32`, and `u64` are unsigned. For width N, unsigned values run from 0 through 2^N−1 and signed values from −2^(N−1) through 2^(N−1)−1.

Integer arithmetic first computes the mathematical result. The next fixed-width or constrained destination checks it. Division truncates toward zero; remainder satisfies `a % b == a - (a / b) * b`. Division or remainder by zero is an error before a write can occur.

```kakoi
fn main() {
    let byte: u8 = 255;
    let mathematical = byte + 1;
    print(mathematical);
}
```

The program prints 256. Writing `mathematical` back to a strict `u8` would fail rather than truncate high bits.

## Binary64 `float` {#float}

`float` uses IEEE 754 binary64. Decimal literals round once to nearest, ties to even. Operations round separately and may produce infinities, signed zeros, or Kakoi's single observable NaN. A bounded interval excludes NaN; the unconstrained type accepts it. v0.3.0 language rules specify floats, but the current candidate compiler does not execute them.

## Exact `rational` {#rational}

`rational` stores exact integer ratios with a nonzero denominator. Values normalize by greatest common divisor and keep a positive denominator. Construct integer ratios explicitly; there is no implicit promotion from `int`.

```text
let half = rational(1) / rational(2);  // exact 1/2
type Chance is rational[0..1];
```

Fraction syntax such as `1/2` is available for rational constraint constants. In an expression, `/` remains division, so use rational operands for an exact fraction. The current candidate compiler does not yet execute this category.

## No implicit numeric promotion {#numeric-categories}

Arithmetic requires one numeric category on both sides. Integer widths may mix because integer operators compute in `int`; `float` and `rational` never join an integer expression implicitly. Constructors make a supported conversion explicit.

## Common mistake {#common-mistake}

Do not expect a fixed-width operation to wrap like machine arithmetic. The mathematical result survives until a destination checks it, and no integer conversion silently discards high bits.

## Exercise {#exercise}

Compute the ranges of `i8` and `u8`. Then predict which of `u8(255)`, `u8(256)`, and storing `u8(255) + 1` in `int` will pass.

## Reference {#reference}

See the normative [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints) summary and grammar.

## Next chapter {#next}

Continue to [Bool, char, and string](/Kakoi/en/learn/bool-char-string/) for logic and Unicode text.
