# Constraints

## Learning objective {#learning-objective}

Read interval syntax precisely, combine finite alternatives and structural conditions, and understand when membership supplies evidence for a later write.

## Closed, open, and stepped ranges {#ranges}

`[a..b]` includes both endpoints. Parentheses exclude an endpoint: `(a..b]`, `[a..b)`, and `(a..b)` are open and half-open forms. Omitting a bound produces `[..b]` or `[a..]`. A positive `step N` selects every Nth value from the lower anchor.

```text
int[1..6]                 // 1 through 6
int[0..10 step 2]         // 0, 2, 4, 6, 8, 10
float[0.0..1.0)           // includes 0.0, excludes 1.0
char['a'..'z']            // Unicode scalar order
```

Reversed bounds denote an empty set. Fixed-width bases still impose their own limits. Rational intervals use exact rational constants; not every bounded interval is finite or eligible for iteration and sampling.

## Points, alternatives, and set expressions {#alternatives}

Vertical bars inside one constraint list alternatives: `int[1 | 4..6 | 10]`. At the type-expression level, `|` is union, `&` is intersection, and `\` is difference. The resulting domain keeps holes; its minimum, maximum, and size are computed from distinct admitted values only when the required evidence exists.

## String and array conditions {#structured-conditions}

Strings can constrain `len`, UTF-8 `bytes`, allowed `chars`, bounded `pattern`, `prefix`, `suffix`, `contains`, and lexical range. Arrays use `len`, `unique`, and `sorted`, while their element type remains invariant. Conditions in one list all hold; duplicate keys that would contradict the constraint structure are invalid declarations.

```text
type FileId is string[
    len: 8,
    bytes: 8..10,
    prefix: "id-",
    suffix: ".koi"
];
type Hand is array<int[1..13]>[len: 5, unique: true, sorted: asc];
```

## Predicates, membership, and narrowing {#predicates-and-membership}

`where` adds a pure terminating predicate after ordinary base and component checks. Its implicit candidate is `value`. A predicate can relate record fields or call eligible validation helpers, but validation may not perform arbitrary effects or recurse without a termination proof.

`candidate in T` tests the original candidate; it does not run `T`'s policy. A successful runtime membership test narrows the unchanged value on the true branch and can provide evidence for a strict destination. Recomputing the expression or drawing a fresh value loses that witness.

This complete supported example prints `4`.

```kakoi
type EvenDigit is int[0..9] where value % 2 == 0;

fn main() {
    let digit: EvenDigit = 4;
    print(digit);
}
```

```text
type EvenDigit is int[0..9] where value % 2 == 0;

fn keep(raw: int) -> EvenDigit {
    if (raw in EvenDigit) {
        return raw;
    }
    return 0;
}
```

## Common mistake {#common-mistake}

Do not read `a..b` as universally finite. An exact rational interval has infinitely many values, and an opaque predicate can prevent the checker from proving countability even over a finite-looking cover.

## Exercise {#exercise}

Write an integer domain containing 2 and every multiple of 3 from 6 through 30, but not 18. Then write a membership guard that stores an unchanged input in that type.

## Reference {#reference}

See the normative [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints), [Static checking](/Kakoi/en/reference/language/#static-checking), and [Sets and sampling](/Kakoi/en/reference/language/#sets-and-sampling) summaries.

## Next chapter {#next}

Continue to [Boundary behavior](/Kakoi/en/learn/boundary-behavior/) to decide what a destination does when a candidate is outside its domain.
