# The Kakoi Book

This book is the complete learning path for Kakoi language edition v0.3.0. It is written for programmers who are new to Kakoi as well as readers evaluating its type-driven approach to reliable data.

> Kakoi v0.3.0 is a development preview. Examples in this book are checked against the compiler in this repository, and documented limits are called out where they matter.

## Choose how to read {#reading-modes}

### Start from the beginning {#mode-sequential}

Install the compiler, run the clock program, and continue chapter by chapter. This route introduces syntax only when the model behind it is ready to use.

### Tour the type system {#mode-types}

If you already program in another language, begin with the fundamental types and constraints, then return to the worked programs to see boundary behavior in context.

### Use it as a handbook {#mode-handbook}

Use the chapter navigation and page outlines to jump to a specific concept. Exact grammar, diagnostics, CLI behavior, and compiler limits live in the [Reference](/Kakoi/en/reference/).

## Part I: Foundations {#getting-started}

- [Design philosophy](/Kakoi/en/learn/philosophy/) explains valid-value sets, constraints, boundary policies, and conservative proof boundaries.
- [Getting started](/Kakoi/en/learn/getting-started/) takes you from installation to a complete `.koi` clock and compares checking, interpreted execution, and native execution.
- [Bindings and values](/Kakoi/en/learn/bindings-and-values/) covers `let`, `var`, annotations, inference, declared and flow types, nominal identity, constructors, and `base`.

## Part II: Fundamental types {#fundamental-types}

- [Type map](/Kakoi/en/learn/types/) lists every primitive, aggregate category, and the result-only role of `void`.
- [Numbers](/Kakoi/en/learn/numbers/) covers arbitrary and fixed-width integers, binary64 `float`, and exact `rational` values.
- [Bool, char, and string](/Kakoi/en/learn/bool-char-string/) covers logic, Unicode scalars, UTF-8 byte counts, and text constraints.

## Part III: Domain modeling {#domain-modeling}

- [Arrays, records, and enums](/Kakoi/en/learn/arrays-records-enums/) introduces aggregate shapes, literal inference, component invariance, variants, and weights.
- [Named types](/Kakoi/en/learn/named-types/) explains nominal identity, direct refinements, constructors, and deliberate conversion with `base`.
- [Constraints](/Kakoi/en/learn/constraints/) covers intervals, alternatives, structural conditions, predicates, membership, and narrowing.
- [Boundary behavior](/Kakoi/en/learn/boundary-behavior/) compares strict rejection, directional correction, replacement, custom branches, and extension actions.

## Part IV: Programs and evidence {#programs-and-evidence}

- [Control flow and functions](/Kakoi/en/learn/control-flow/) covers scoped conditions, short-circuit logic, finite loops, calls, returns, and recursion limits.
- [Sets and sampling](/Kakoi/en/learn/sets-and-sampling/) covers set algebra, metadata, deterministic enumeration, direct and counted draws, seeds, and weights.
- [Reading diagnostics](/Kakoi/en/learn/diagnostics/) distinguishes invalid values, missing proof, incompatible types, unsupported features, and incomplete checks.

## Part V: Apply and continue {#going-further}

- [Reservation tutorial](/Kakoi/en/learn/reservation/) combines nominal fields, text and interval constraints, a record predicate, input membership, and stable diagnostics.
- [Next steps](/Kakoi/en/learn/next-steps/) maps the Book to the exact language, compiler, CLI, tools, conformance, and roadmap boundaries.
