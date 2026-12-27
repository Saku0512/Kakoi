# Control flow and functions

## Learning objective {#learning-objective}

Build programs from scoped blocks, conditions, finite loops, function calls, explicit returns, and bounded recursion.

## Conditions and short-circuit logic {#conditions}

`if (condition) { ... } else { ... }` requires a `bool`. Every braced body has its own lexical scope. An `else if` condition runs only when every preceding branch was false.

`&&` and `||` use short-circuit evaluation: the right operand runs only when the left operand cannot decide the result. Static checking still requires both operands to have compatible Boolean types, but a skipped operand causes no runtime effects or lifetime cost.

## Finite loops {#finite-loops}

`for (item in T) { ... }` enumerates each distinct value of an eligible finite type exactly once in deterministic order. Integer domains use ascending order. Empty domains run zero iterations. Infinite domains and domains whose finiteness cannot be established are invalid loop sources.

```kakoi
fn sum() -> int {
    var total = 0;
    for (n in int[1..5]) {
        total += n;
    }
    return total;
}

fn main() {
    print(sum());
}
```

Loop variables are immutable and scoped to the body. Each iteration observes writes from the previous iteration. A `return` inside a nested loop exits the whole function.

## Functions, calls, and returns {#functions}

Declare parameters with names and types, then an optional `-> Result`. Without the arrow a function returns `void`. Arguments evaluate once from left to right. The parameter destination checks each argument, and the result destination checks every `return`.

A value-returning function must return a value on every reachable path and cannot fall through. A `void` function uses bare `return;` or falls off its end. Functions cannot capture a caller's local bindings; pass values explicitly.

## Recursion and limits {#recursion}

Direct and mutual recursion are legal when ordinary checking succeeds. The current interpreter and native runtime allow 256 active frames including `main`; the next call fails with `RecursionLimit`. Static checking still analyzes every function body, including uncalled bodies, and recursive summaries do not manufacture new range evidence.

## Common mistake {#common-mistake}

Do not assume a loop over a bounded-looking type is automatically finite. Exact rational intervals contain infinitely many points, and an opaque `where` predicate can leave eligibility unproved.

## Exercise {#exercise}

Write a function that returns the first value in `int[10..20]` divisible by 3. Add an explicit fallback return and explain why every path now supplies the declared result.

## Reference {#reference}

See [Programs and expressions](/Kakoi/en/reference/language/#programs-and-expressions), [Static checking](/Kakoi/en/reference/language/#static-checking), and [Conformance and limits](/Kakoi/en/reference/language/#conformance-and-limits).

## Next chapter {#next}

Continue to [Sets and sampling](/Kakoi/en/learn/sets-and-sampling/) to enumerate and draw from domains.
