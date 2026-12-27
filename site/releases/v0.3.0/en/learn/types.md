# Type map

## Learning objective {#learning-objective}

Recognize every v0.3.0 value category, choose the right primitive base, and know which aggregate chapters to read next.

## Complete type table {#complete-type-table}

| Type | Admitted values |
| --- | --- |
| `int` | Arbitrary-precision integers |
| `i8`, `i16`, `i32`, `i64` | Signed integers of the stated width |
| `u8`, `u16`, `u32`, `u64` | Unsigned integers of the stated width |
| `float` | IEEE 754 binary64 values |
| `rational` | Exact normalized ratios with a nonzero denominator |
| `bool` | `true` and `false` |
| `char` | One Unicode scalar value |
| `string` | A finite sequence of Unicode scalar values |
| `array<T>` | A finite ordered sequence whose elements have type `T` |
| `struct` | A record with a fixed set of named fields |
| `enum` | One variant from a declared set |
| `void` | No value; only the absence of a function result |

In this book, `void` represents only the absence of a function result—it is never a value, constructor, type operand, or metadata receiver. A function with no explicit `->` result returns `void`.

## Scalars and aggregates {#scalars-and-aggregates}

Numbers, `bool`, `char`, and `string` are scalar categories. `array<T>`, `struct`, and `enum` describe aggregate or declared domains. Aggregate components keep their own types; an outer conversion does not silently rebuild every element or field.

```kakoi
fn main() {
    let ready: bool = true;
    let marker: char = 'K';
    let name: string = "Kakoi";
    print(ready, marker, name);
}
```

## Names refine meaning {#names-refine-meaning}

Constraints can narrow a primitive or aggregate domain. A `type` declaration adds nominal identity to that domain. The choice between an inline constraint and a name is therefore also a choice about whether values should remain distinguishable in APIs.

The language edition specifies every row above. The v0.3.0 candidate compiler executes a subset: consult the compiler reference before relying on `float`, `rational`, arrays, or extension features in a runnable example.

## Common mistake {#common-mistake}

Do not use `void` as a unit value or placeholder field. It describes only a missing function result and cannot appear where an expression value is required.

## Exercise {#exercise}

Classify each table row as numeric scalar, nonnumeric scalar, aggregate, or result-only. Then choose whether a user identifier should stay `int[1..]` or receive a nominal `UserId` declaration.

## Reference {#reference}

The normative type grammar and value rules are in [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints).

## Next chapter {#next}

Continue to [Numbers](/Kakoi/en/learn/numbers/) for integer widths, binary64 behavior, and exact ratios.
