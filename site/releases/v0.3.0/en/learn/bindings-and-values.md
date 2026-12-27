# Bindings and values

## Learning objective {#learning-objective}

Choose between `let` and `var`, understand annotations and inference, and keep a value's nominal identity separate from its underlying representation.

## Immutable and mutable bindings {#let-and-var}

`let` creates an immutable binding and `var` permits reassignment. Both require an initializer. Parameters and loop variables are immutable. A block creates a lexical scope, and a binding becomes visible only after its initializer.

```kakoi
type UserId is int[1..9999];

fn main() {
    let id: UserId = 7;
    var attempts: int[0..3] = 0;
    attempts += 1;
    print(base(id), attempts);
}
```

## Annotations and inference {#annotations-and-inference}

An annotation fixes the declared destination: `var attempts: int[0..3]`. Without an annotation, an initializer supplies the type. A named initializer keeps its name. An unnamed `let` keeps its inferred type, while an unannotated `var` is widened enough to accept later values of its underlying type.

The declared type controls permitted future writes. The flow type records the values currently possible at one program point. A guard may narrow flow facts, and a successful assignment replaces them, but neither operation silently changes the declared type.

## Nominal identity and `base` {#nominal-identity}

Every `type` declaration creates a distinct nominal type. Two declarations based on `int[0..100]` are still different concepts. Convert deliberately with `Destination(base(source))`. `base` removes only the outer name; it does not erase nested identities or lifetime limits.

## Common mistake {#common-mistake}

Do not assume equal ranges make named values interchangeable. A `Battery` cannot enter an `HP` destination without an explicit change of identity, even when both admit 0 through 100.

## Exercise {#exercise}

Declare `type AccountId is int[1..9999];` beside `UserId`. Try assigning a `UserId` directly to it, then repair the program with `AccountId(base(id))`.

## Reference {#reference}

See [Programs and expressions](/Kakoi/en/reference/language/#programs-and-expressions) and [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints).

## Next chapter {#next}

Continue to the [Type map](/Kakoi/en/learn/types/) for every primitive and aggregate category in v0.3.0.
