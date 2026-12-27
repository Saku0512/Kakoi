# Boundary behavior

## Learning objective {#learning-objective}

Choose a safe response for an out-of-domain candidate and distinguish strict checks, directional correction, whole-domain replacement, and extension-only actions.

## The stored domain is invariant {#domain-invariant}

A boundary policy never enlarges the stored domain. It runs at a completed destination write or explicit construction and must produce a value that belongs to the declared type. It cannot repair a base-type mismatch, change an incompatible nominal identity, or rebuild aggregate components.

Membership remains observational: `x in T` tests `x` and never applies `T`'s policy.

## Built-in actions {#built-in-actions}

| Action | Meaning and eligibility |
| --- | --- |
| `strict` | Reject any candidate outside the domain; this is the default. |
| `clamp` | Move underflow/overflow to the nearest included endpoint of an eligible interval. |
| `wrap` | Continue cyclically across an eligible integer or character interval. |
| `bounce` | Reflect repeatedly at the ends of an eligible integer or character interval. |
| `random` | Replace a failed candidate by a draw from an eligible finite domain. |
| `respawn(c)` | Replace failure with the valid constant `c`. |
| `die` | Mark a failed value dead; this belongs to the lifetime extension. |

The short form applies one built-in to every failure, for example `type Hour is int[0..23] => wrap;`. The following candidate-supported example prints `0 7`.

```kakoi
type Level is int[0..10] => clamp;
type Position is int[0..10] => bounce;

fn main() {
    print(Level(-2), Position(13));
}
```

A policy block can separate directions in language v0.3.0. Directional policy blocks are outside the current candidate executable subset.

```text
type Mixed is int[0..10] {
    underflow => clamp;
    overflow => bounce;
};
```

Directional actions require an ordered domain with usable bounds and no unsupported gaps. `random` requires evidence that a population can be sampled. `respawn` must itself be a valid destination constant. `die`, lifetimes, and custom evolution are extension material and may be disabled.

## Custom branches and one final check {#custom-branches}

Explicit `underflow` and `overflow` branches can use a built-in, `evolve(Target)` in the transition extension, or an eligible custom expression. The implicit `value` is the candidate without the destination's outer name. The action result is checked once against the destination; its policy is not recursively replayed.

Failures in an interior gap or final `where` predicate have no direction. A whole-type `strict`, `random`, or valid `respawn` can cover applicable nondirectional failures; a directional-only block cannot pretend they are underflow or overflow.

## Float, NaN, and exact limits {#float-and-nan}

Directional `float` correction has additional requirements. NaN is unordered, fails bounded interval membership, and cannot select underflow or overflow. Infinite endpoints and excluded endpoints also affect whether a nearest bound or cycle exists. Do not reduce these rules to “all numeric ranges support clamp.” Follow the exact [Boundary behavior reference](/Kakoi/en/reference/language/#boundary-behavior) whenever `float`, NaN, open bounds, gaps, or predicates are involved.

## Common mistake {#common-mistake}

Do not attach a directional action to a disconnected domain and assume every failure has a direction. Interior holes need a whole-domain action or a strict rejection.

## Exercise {#exercise}

Model an audio level from 0 through 100 that clamps, and an angle from 0 through 359 that wraps. For each type, state what construction from −1 and 361 produces and why membership answers remain unchanged.

## Reference {#reference}

The complete eligibility, direction, and finalization rules are in [Boundary behavior](/Kakoi/en/reference/language/#boundary-behavior).

## Next chapter {#next}

Continue to the [Reservation tutorial](/Kakoi/en/learn/reservation/) for a compact applied model, then proceed to the program-building chapters.
