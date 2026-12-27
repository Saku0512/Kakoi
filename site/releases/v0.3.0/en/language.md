# The Kakoi language

Kakoi describes admissible values and boundary behavior in types. This overview maps ideas to the explanatory Book and to normative specification sections. Language edition v0.3.0 and compiler release v0.3.0 are separate versions; support limits belong to the compiler reference.

## Values first {#values-first}

A type is a set of valid stored values. Constraints narrow the set, a name gives it nominal identity, and a policy chooses an eligible response when a destination receives an out-of-domain candidate. Start with [Design philosophy](/Kakoi/en/learn/philosophy/) and [Type map](/Kakoi/en/learn/types/), then use the normative [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints).

## Constraints and evidence {#constraints-and-evidence}

Intervals, alternatives, string/array conditions, and pure `where` predicates describe domains. Membership observes the original value and can narrow an unchanged candidate; it never runs a correction policy. Learn from [Constraints](/Kakoi/en/learn/constraints/) and confirm decisions under [Static checking](/Kakoi/en/reference/language/#static-checking).

## Boundaries are explicit {#boundaries}

Strict rejection is the default. Eligible domains can use directional correction or whole-domain replacement, but a policy never enlarges the stored domain or fixes incompatible identity. [Boundary behavior](/Kakoi/en/learn/boundary-behavior/) explains the model; [Boundary behavior in the specification](/Kakoi/en/reference/language/#boundary-behavior) defines exact eligibility.

## Programs preserve the model {#programs}

Bindings, fields, elements, parameters, and returns are typed destinations. Conditions and membership supply flow evidence; finite loops enumerate proven domains; function calls check both arguments and results. Continue with [Control flow and functions](/Kakoi/en/learn/control-flow/).

## Records {#records}

`struct` defines a fixed set of named fields. Record literals construct every field against its destination, and a pure predicate can relate completed fields. Component types remain invariant after construction. The [aggregate chapter](/Kakoi/en/learn/arrays-records-enums/) explains the model.

## Enums {#enums}

`enum` defines a closed set of distinct variants selected through the type name. Simple variants are in the candidate compiler subset; weights and broader sampling rules remain separately documented language features.

## Character sets {#character-sets}

`char` contains one Unicode scalar. A named character domain can constrain every scalar in a string through `chars`, independently from scalar `len` and UTF-8 `bytes`.

## Patterns {#patterns}

`string[pattern: /.../]` applies Kakoi's bounded whole-string pattern language. The candidate supports the documented regular subset without captures, backreferences, lookaround, or flags.

## Where predicates {#where-predicates}

A pure terminating `where` predicate filters a scalar or completed record after ordinary component checks. Its implicit `value` is the candidate. Validation cannot perform I/O, draws, or writes.

## Supported example {#supported-example}

This complete program uses only the documented compiler v0.3.0 candidate subset. The documentation verifier checks and interprets the exact bytes and expects `confirmed ABC 540 600`.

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

## Specification, implementation, and limits {#compiler-limits}

The language edition includes arrays, exact rationals, floats, counted and weighted sampling, and separately gated extensions. The candidate compiler implements a documented subset; an otherwise valid unsupported core construct reports `UnsupportedCore`. Resource exhaustion reports an incomplete check rather than acceptance or rejection.

Use [Next steps](/Kakoi/en/learn/next-steps/) to choose the right document and [Conformance and limits](/Kakoi/en/reference/language/#conformance-and-limits) for the normative boundary. Use the [compiler reference](/Kakoi/en/reference/compiler/) for implemented source and exact resource limits.
