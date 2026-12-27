# Design philosophy

## Learning objective {#learning-objective}

Understand the question Kakoi asks first: which values are valid, and what must happen when a computation leaves that set?

## Put invalid states outside the type {#invalid-states}

A Kakoi type denotes a set of admissible values. `int[0..23]` is not documentation attached to an integer; it is the integer domain from 0 through 23. A named declaration adds a distinct identity, so `Hour` can carry meaning that a plain integer does not.

This moves a rule close to every boundary that must preserve it. Initializers, assignments, arguments, returns, fields, and elements all check their destination. A rejected program does not begin execution.

```kakoi
type Hour is int[0..23] => wrap;

fn main() {
    var hour: Hour = 23;
    hour += 1;
    print(hour);
}
```

## Constraints describe; policies respond {#constraints-and-policies}

A constraint narrows a domain. A boundary policy says what a completed write or explicit construction does with an out-of-domain candidate. `strict` rejects, while an eligible interval can use actions such as `clamp`, `wrap`, or `bounce`. A policy never makes an invalid value valid; it produces another value that must belong to the declared domain.

Membership is deliberately different. `24 in Hour` is `false` because it examines 24 itself. `Hour(24)` is 0 because construction applies `Hour`'s policy.

## Prefer conservative proof boundaries {#proof-boundaries}

Kakoi accepts a strict write when the checker can prove every reachable candidate fits, or when an unchanged runtime membership guard supplies that evidence. It does not guess from programmer intent. When evidence is missing, make the destination, conversion, or guard explicit.

This philosophy keeps the language specification separate from the current compiler subset. The book teaches language edition v0.3.0 and marks features that the v0.3.0 candidate does not yet execute.

## Common mistake {#common-mistake}

Do not expect `in` to repair a value or run a policy. Use membership to ask a question; use a constructor or destination write when correction is intended.

## Exercise {#exercise}

Change `wrap` to `clamp` in the example and predict the result before running it. Then test `24 in Hour` and explain why the answer does not change with the policy.

## Reference {#reference}

The normative rules are in [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints) and [Boundary behavior](/Kakoi/en/reference/language/#boundary-behavior).

## Next chapter {#next}

Continue to [Getting started](/Kakoi/en/learn/getting-started/) and run a complete program through the checker and both execution paths.
