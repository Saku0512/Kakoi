# Bool, char, and string

## Learning objective {#learning-objective}

Use logical values and Unicode text without confusing scalar counts, UTF-8 byte counts, and visible user-perceived characters.

## Boolean values {#bool}

`bool` contains exactly `true` and `false`. Conditions require a Boolean; Kakoi does not treat numbers or strings as truthy. `!`, `&&`, and `||` operate on booleans, and the latter two short-circuit. Comparisons and membership tests also produce `bool`.

## Unicode scalar characters {#char}

`char` contains one Unicode scalar value. A literal uses single quotes and may use escapes such as `\n` or `\u{6d77}`. Character ranges follow scalar order and skip surrogate code points. They do not apply locale collation, case folding, or normalization.

## Strings and their measures {#string}

`string` is a finite sequence of Unicode scalar values. A string literal uses double quotes. `len` counts scalars and `bytes` counts its UTF-8 encoding. Conditions can also require allowed `chars`, a bounded `pattern`, `prefix`, `suffix`, `contains`, lexical range, or uniqueness/sorting where applicable.

```kakoi
type Initial is char['A'..'Z'];
type Label is string[len: 1..8, prefix: "K"];

fn main() {
    let initial: Initial = 'K';
    let label: Label = "Kakoi";
    print(true, initial, label);
}
```

Quoted literals support escaped quotes, backslash, `\n`, `\r`, `\t`, and `\u{hex}`. A decoded character literal must contain exactly one scalar. Strings and characters are not normalized automatically.

## Indexing and boundaries {#indexing}

Strings use zero-based indexing by Unicode scalar position, not UTF-8 byte offset. A position is valid when `0 <= i < len`. A statically impossible index is rejected; a value not proven safe is checked at runtime.

## Common mistake {#common-mistake}

Do not assume `len` and `bytes` agree. `"海"` has scalar length 1 and occupies 3 UTF-8 bytes; an emoji can occupy 4 bytes while still being one scalar.

## Exercise {#exercise}

Declare a string type that begins with `id-`, contains exactly eight scalars, and uses 8 through 10 UTF-8 bytes. Test `"id-海.koi"` and `"id-🐚.koi"` with membership before assigning either value.

## Reference {#reference}

See the normative [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints) summary and grammar.

## Next chapter {#next}

Apply these ideas in the [Reservation tutorial](/Kakoi/en/learn/reservation/). The following Book part expands the aggregate and constraint rules in full.
