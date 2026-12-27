# Arrays, records, and enums

## Learning objective {#learning-objective}

Model ordered collections, fixed records, and closed choices while preserving the exact types of every component.

## Arrays and literal inference {#arrays}

`array<T>` is a finite ordered sequence of `T`. Array literals use `[a, b]`; indexing is zero-based. A destination such as `array<int>` supplies the element type, including to `[]`. Without a destination, literal inference selects one common element type before any element is finalized. An empty literal therefore needs context.

Array constraints include scalar `len`, element `unique`, `sorted: asc|desc`, and outer set/predicate rules. Length counts elements. The verified example below exercises basic arrays; consult the compiler reference for the exact boundary of advanced constraints and operations.

```text
let values = [1, 2, 3];
let empty: array<int> = [];
type Pair is array<int>[len: 2];
type OrderedNames is array<string>[len: 1..8, unique: true, sorted: asc];
```

The following complete example is checked by the documentation verifier and prints `[1, 2]` with the matching compiler.

```kakoi
type Pair is array<int>[len: 2];

fn main() {
    let pair: Pair = [1, 2];
    print(pair);
}
```

## Component invariance {#component-invariance}

Component invariance means a completed array can enter another destination only when its element type is structurally the same. Flow facts about current values do not change that type. An `array<int>` does not become `array<Hour>` merely because every stored integer happens to fit; rebuild it with an `Hour` destination so each element performs a real write.

Literal inference can preserve one shared nominal element identity. Mixing named and unnamed elements without an expected element type is rejected rather than silently stripping the name.

## Records and field identity {#records}

`struct { field: Type; }` defines a fixed record shape. A record literal is `{ field: value }`. Field order does not change the shape, but field names and field types must match exactly for a completed record write. This struct field identity prevents a record with a plain `int` field from being treated as one whose field is an `Hour`.

```text
type Window is struct {
    title: string[len: 1..80];
    width: u16[1..];
    height: u16[1..];
} where value.width <= 7680 && value.height <= 4320;

let window: Window = { title: "Kakoi", width: 1280, height: 720 };
```

A record predicate can relate fields in ways component constraints cannot. The candidate is exposed as `value`; validation must be pure and terminating.

## Enum variants and weights {#enums}

`enum { idle, running, failed }` defines a closed set of distinct variants. Qualify one through its named enum, such as `State.running`. Every enum definition has its own underlying variant domain.

```text
type State is enum { idle, running, failed };
type Weather is enum {
    clear @weight(6),
    rain @weight(3),
    storm @weight(1),
};
```

The `@weight` annotation supplies positive integer sampling weight for enum variants. Weighted sampling follows language rules but is outside the current candidate executable subset. A simple unweighted enum is supported.

## Common mistake {#common-mistake}

Do not expect an outer constructor or `base` call to rebuild component types. It changes only the outer identity; array elements and record fields remain invariant.

## Exercise {#exercise}

Define a three-element RGB array with `u8` elements, then a `Pixel` record containing that array and integer coordinates. Identify which writes construct components and which move a completed aggregate.

## Reference {#reference}

See the normative [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints) grammar and aggregate summary.

## Next chapter {#next}

Continue to [Named types](/Kakoi/en/learn/named-types/) to add identity and refine an existing domain.
