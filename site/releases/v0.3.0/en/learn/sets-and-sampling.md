# Sets and sampling

## Learning objective {#learning-objective}

Combine value sets, inspect proven metadata, enumerate finite domains, and replay direct or counted draws with an explicit seed.

## Union, intersection, and difference {#set-operators}

Type expressions use `|` for union, `&` for intersection, and `\` for difference. Operations act on admitted values while nominal compatibility remains a separate rule. Parentheses make grouping explicit.

```text
type Die is int[1..6];
type Even is Die & int[2 | 4 | 6];
type Edge is Die[1 | 6];
type Middle is Die \ Edge;
type OddOrEdge is int[1 | 3 | 5] | Edge;
```

The final set keeps holes and removes duplicates. The checker reasons about each operation under a work budget; it does not blindly enumerate huge spans.

## Metadata and deterministic enumeration {#metadata-and-enumeration}

For an eligible type, `T::min`, `T::max`, and `T::size` expose proven extrema and cardinality. Each query has its own evidence requirement. An infinite or opaque domain can support membership while lacking size or enumeration.

A finite `for (x in T)` visits distinct values deterministically: integer and character domains use ascending order, arrays and records use their defined product order, and enums use declaration order. Metadata and enumeration observe the value set; they do not apply a boundary policy.

## Direct draws and seed replay {#draws}

`?T` draws one uniformly selected distinct value from an eligible finite domain. The named type is retained. The CLI option `--seed N` makes the choice stream reproducible across the interpreter and native execution for the same build.

```kakoi
type Die is int[1..6];

fn main() {
    let roll = ?Die;
    print(Die::min, Die::max, Die::size, roll);
}
```

Run it with `kakoi run FILE --seed 2026 --interpret` and with a native optimization level to replay the first choice.

## Counted draws and weights {#counted-draws}

The notation `n?T` describes the general counted-draw form; source code uses an immediate integer such as `3?Die`. It returns `array<T>` and samples with replacement. A zero count is valid only when the population itself is eligible. Counted draws are language v0.3.0 core but remain outside the current candidate executable subset.

Enum variants can use `@weight(k)`. Weighted sampling chooses according to positive integer weights; ordinary membership, size, extrema, and `for` still see each variant once. Weighted enums are also outside the current candidate subset.

The `odds { ... }` probability query and lifetime-sensitive sampling belong to extensions. Follow their exact reference contracts instead of treating them as ordinary beginner core.

## Common mistake {#common-mistake}

Do not assume a bounded domain is uniformly drawable. A rational interval between 0 and 1 is bounded but infinite, and an opaque predicate can leave the finite population unknown.

## Exercise {#exercise}

Define a d6, its even outcomes with intersection, and its non-edge outcomes with difference. Predict all three metadata values, then replay a seeded direct draw in both execution paths.

## Reference {#reference}

See [Sets and sampling](/Kakoi/en/reference/language/#sets-and-sampling) and the [Extensions](/Kakoi/en/reference/language/#extensions) boundary.

## Next chapter {#next}

Continue to [Reading diagnostics](/Kakoi/en/learn/diagnostics/) to turn rejected checks into concrete fixes.
