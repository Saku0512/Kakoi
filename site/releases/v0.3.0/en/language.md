# Language reference

These pages describe compiler v0.3.0 implementing part of language edition v0.3.0. A language edition and a compiler release are separate versions. The [language specification](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/language-specification.md) is broader than the supported compiler subset.

## Supported example {#supported-example}

Type declarations use `is` between the name and definition; `=` remains the value-assignment operator. This complete program combines a simple enum, a Unicode character domain, `chars`, a pattern, a record and a pure `where` predicate. The documentation test checks and interprets these exact bytes with the compiler from this release branch; it prints `confirmed ABC 540 600`.

```kakoi
type Status is enum { pending, confirmed };
type Upper is char['A'..'Z'];
type Code is string[len: 3, chars: Upper, pattern: /[A-Z]{3}/];
type Window is struct { start: int[0..1440]; end: int[0..1440]; } where { value.start < value.end };

fn main() {
    let status = Status.confirmed;
    let code: Code = "ABC";
    let window: Window = { start: 540, end: 600 };
    print(status, code, window.start, window.end);
}
```

## Records {#records}

`struct` declares a fixed record shape. Record literals name every field, field access uses `.`, and completed record writes keep component types invariant. Compiler v0.3.0 supports construction, selection, equality-compatible membership and guard narrowing for the reservation subset. Arrays and record mutation remain deferred.

## Enums {#enums}

`enum` declares distinct, payload-free variants such as `type Status is enum { pending, confirmed };`. Select a variant as `Status.confirmed`. The compiler supports simple variants, printing and equality; payload variants and exhaustive pattern matching are deferred.

## Character sets {#character-sets}

A `char` range is a set of Unicode scalar values. `string[chars: Allowed]` requires every scalar in a string to belong to the named character domain. This is separate from `len`, which counts scalars, and `bytes`, which counts UTF-8 bytes.

## Patterns {#patterns}

`string[pattern: /.../]` matches the entire Unicode scalar sequence. The supported regular subset includes literals, classes, groups, alternatives and bounded quantifiers. It has no captures, backreferences, lookaround or flags. Pattern delimiters and bytes are preserved by the formatter.

## Where predicates {#where-predicates}

A pure `where` predicate filters a scalar or completed record. In `where { value.start < value.end }`, `value` is the candidate record. Field constraints run before the record predicate, so an invalid guest name is diagnosed before a reversed interval. Predicates cannot perform I/O, draws or writes.

## Compiler limits {#compiler-limits}

The compiler limits tokens, literal digits, nesting, loop-rank transfers, flow alternatives and analysis work. A limit reached before a decision exits with status 4 and `ResourceLimit`; it is not acceptance or rejection. Runtime calls allow 256 active frames including `main`. See the [compiler limits](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md#results-and-limits) for exact bounds.

## Deferred features {#deferred-features}

The v0.3.0 compiler does not implement arrays, record mutation, enum payloads, exhaustive matching, counted draws or extensions. Valid source using an unimplemented core construct reports `UnsupportedCore` with status 3. Do not use the language specification alone as a compiler support matrix.
