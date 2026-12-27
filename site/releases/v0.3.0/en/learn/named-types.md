# Named types

## Learning objective {#learning-objective}

Use names to separate concepts with identical representations, refine a named domain without losing identity, and make every identity change explicit.

## Every declaration is distinct {#distinct-identities}

`type` introduces nominal identity. `HP` and `Battery` below admit the same base integers, but their values are not interchangeable. This protects APIs from mixing concepts that happen to share a representation.

```kakoi
type HP is int[0..100];
type Battery is int[0..100];

fn main() {
    let battery: Battery = 80;
    let health: HP = HP(base(battery));
    print(health);
}
```

An unnamed, base-compatible value may enter a named destination if it satisfies the constraints or policy. An already named value cannot silently take a different name.

## Constructors and nominal conversion {#constructors-and-base}

`HP(x)` is a constructor. It performs a destination check and applies `HP`'s eligible boundary policy. To perform a nominal conversion from `Battery` to `HP`, write `HP(base(battery))`: `base` explicitly removes the source's outer name, then the constructor establishes the destination name.

`base` preserves the primitive category and nested identities. On a record or array it removes only the outer name, not field or element types. On an unnamed value it changes nothing.

## Direct refinements {#refinements}

`Hour[0..11]` is a direct refinement of `Hour`: it keeps the `Hour` identity and intersects its value domain. A write directly to that refinement is strict even if `Hour` has `wrap`. To give the smaller domain its own correction policy, declare a new named type instead.

```text
type Hour is int[0..23] => wrap;
let early: Hour[0..11] = 9;
let rejected: Hour[0..11] = 25;  // strict refinement; does not wrap
type Morning is Hour[0..11] => wrap;
```

Named aggregates follow the same outer-identity rules plus component invariance. A constructor cannot use flow facts to change an existing component type.

## Common mistake {#common-mistake}

Do not use `base` merely to silence an error. It is an explicit semantic decision to discard the outer concept name. Place it where that boundary is meaningful and immediately construct the intended destination when appropriate.

## Exercise {#exercise}

Define `Celsius` and `Percentage` over the same integer interval. Confirm that direct assignment fails, then write a conversion function whose name explains why the identity change is valid.

## Reference {#reference}

See the normative [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints) rules for declarations, refinements, and constructors.

## Next chapter {#next}

Continue to [Constraints](/Kakoi/en/learn/constraints/) to describe precise subsets of those types.
